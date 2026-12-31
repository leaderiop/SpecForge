//! `review_lane_cap --lane <slug> --prompt-bytes <n>`: whether a cross-AI review lane may run on the review prompt,
//! the decision gsd-core v1.24.0 makes in `review-lane-invocation.cts` (`resolveLaneCap`, `checkPromptAgainstCap`,
//! `refuseIfOverCap`, `renderPromptRefusalStub`, #4559). A prompt over its lane's cap is refused, never trimmed: the
//! lane does not run, and the stub it leaves names the estimate, the cap, where the cap came from and the key to
//! change (ADR 0343 D2: the size and the cap are an answer, not shell arithmetic).
//!
//! The cap of a lane, highest first: its `review.max_prompt_tokens_per_reviewer.<slug>` (`-1` or unset falls
//! through, `0` is no cap), the global `review.max_prompt_tokens`, then 65% of its context window, floored: the
//! `review.context_window_tokens.<slug>` setting when positive (`0` turns the derived cap off; `-1` or unset takes
//! the lane's declared window: claude 200000, codex 272000, qwen 131072, kimi-code 262144; the other lanes declare
//! none and stay uncapped). CodeRabbit is fed no prompt, so nothing caps it. A prompt exactly at the cap runs.
//!
//! The estimate is upstream's chars/4, rounded up. The prompt lives in the review's temp directory, which
//! `specforge files temp --dir` makes under `<project>/.specforge/tmp/` (the user's home for a loose root): the
//! host's own state, which no declared read reaches (`in_host_state`, `crates/kernel/effects/src/contained.rs`), so a
//! command cannot read it. The workflow passes its size instead, `specforge files stat`'s `size`, the whole file's
//! bytes (`files read` stops at 1 MiB). Upstream divides the prompt's UTF-16 length; a
//! UTF-8 byte count equals it on ASCII text and is never smaller, so this estimate refuses every prompt upstream's
//! does (`[cap-counts-bytes]`, ACCEPTANCE.md).

use serde_json::{Value, json};
use specforge_extension_sdk::prelude::*;

use super::support::{answer, run};

/// The share of a lane's context window a prompt may fill, in percent (upstream's `CONTEXT_WINDOW_HEADROOM`, 0.65).
const HEADROOM_PERCENT: i64 = 65;

/// The lanes and the context window each declares (upstream's `review-lane-descriptor.cts`).
const LANES: &[(&str, Option<i64>)] = &[
    ("claude", Some(200_000)),
    ("codex", Some(272_000)),
    ("coderabbit", None),
    ("opencode", None),
    ("qwen", Some(131_072)),
    ("cursor", None),
    ("antigravity", None),
    ("ollama", None),
    ("lm_studio", None),
    ("llama_cpp", None),
    ("kimi-code", Some(262_144)),
];

/// The lane fed no prompt: a diff-only reviewer (`promptChannel: none`).
const NO_PROMPT: &str = "coderabbit";

/// The reason a refused lane records (upstream's `LANE_UNAVAILABLE.PROMPT_EXCEEDS_CONTEXT`).
pub const REFUSED_REASON: &str = "prompt_exceeds_context";

/// Every reason a refused lane may record: the words `record_review` and the `review` kind take.
pub const REFUSED_REASONS: &[&str] = &[REFUSED_REASON];

/// Where a refused lane's cap may have come from: a refusal has a cap, so never [`Source::None`]'s word.
pub const CAP_SOURCES: &[&str] = &[
    Source::Lane.word(),
    Source::Global.word(),
    Source::ContextWindow.word(),
];

/// Where a lane's cap came from (upstream's `PromptCapSource`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Lane,
    Global,
    ContextWindow,
    None,
}

impl Source {
    const fn word(self) -> &'static str {
        match self {
            Source::Lane => "lane",
            Source::Global => "global",
            Source::ContextWindow => "context-window",
            Source::None => "none",
        }
    }
}

/// A lane's cap: `None` is no cap, and so is `Some(0)` or less (neither ever refuses).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cap {
    pub cap: Option<i64>,
    pub source: Source,
    /// The window the derived cap came from, `None` when no window applied.
    pub window: Option<i64>,
    /// The setting holding the cap or the window, `None` when the cap is the lane's declared window or none.
    pub key: Option<String>,
}

const NO_CAP: Cap = Cap {
    cap: None,
    source: Source::None,
    window: None,
    key: None,
};

fn budget_key(lane: &str) -> String {
    format!("review.max_prompt_tokens_per_reviewer.{lane}")
}

fn window_key(lane: &str) -> String {
    format!("review.context_window_tokens.{lane}")
}

/// The cap of `lane` with the settings `get` reads (upstream's `resolveLaneCap`).
pub fn resolve(lane: &str, declared: Option<i64>, get: impl Fn(&str) -> Option<i64>) -> Cap {
    if lane == NO_PROMPT {
        return NO_CAP;
    }
    let per = budget_key(lane);
    match get(&per) {
        Some(value) if value != -1 => {
            return Cap {
                cap: Some(value),
                source: Source::Lane,
                window: None,
                key: Some(per),
            };
        }
        _ => {}
    }
    if let Some(value) = get("review.max_prompt_tokens") {
        return Cap {
            cap: Some(value),
            source: Source::Global,
            window: None,
            key: Some("review.max_prompt_tokens".to_string()),
        };
    }
    let key = window_key(lane);
    let (window, key) = match get(&key) {
        Some(0) => return NO_CAP,
        Some(value) if value > 0 => (value, Some(key)),
        _ => match declared {
            Some(value) if value > 0 => (value, None),
            _ => return NO_CAP,
        },
    };
    // floor(window * 0.65) in whole numbers: exact, where upstream's float can only agree
    let cap = i128::from(window) * i128::from(HEADROOM_PERCENT) / 100;
    Cap {
        cap: Some(i64::try_from(cap).unwrap_or(i64::MAX)),
        source: Source::ContextWindow,
        window: Some(window),
        key,
    }
}

/// Upstream's `estimateTokens`: a quarter of the prompt's size, rounded up (an empty prompt is 0).
pub fn estimate(bytes: u64) -> u64 {
    bytes.div_ceil(4)
}

/// The refusal detail when `estimated` is strictly over a positive cap, else `None` (upstream's
/// `checkPromptAgainstCap`): the estimate, the cap, its source and window, and the key to change.
pub fn refusal(lane: &str, estimated: u64, cap: &Cap) -> Option<String> {
    let limit = cap.cap.filter(|c| *c > 0)?;
    if estimated <= limit.unsigned_abs() {
        return None;
    }
    let remedy = match cap.source {
        Source::Lane => format!(
            "raise {} or set it to 0 to remove the cap",
            budget_key(lane)
        ),
        Source::Global => format!("raise review.max_prompt_tokens or set {}", budget_key(lane)),
        Source::ContextWindow | Source::None => format!(
            "raise {} if this lane's model has a larger window, or set it to 0 to remove the cap",
            window_key(lane)
        ),
    };
    let window = cap
        .window
        .map(|w| format!(", {w}-token context window"))
        .unwrap_or_default();
    Some(format!(
        "estimated {estimated} tokens exceeds the {limit}-token cap for lane '{lane}' (source: {}{window}); {remedy}",
        cap.source.word()
    ))
}

/// Upstream's `renderPromptRefusalStub`, without its final line break: the text a refused lane's review file holds.
/// Its start, `review did not run: prompt exceeds`, is the marker the review workflow keys on.
pub fn stub(lane: &str, detail: &str) -> String {
    format!("{lane} review did not run: prompt exceeds this lane's context cap ({detail})")
}

/// The answer for `lane` and a prompt of `bytes`: `{lane, estimated_tokens, cap, cap_source, cap_key,
/// context_window_tokens, refused, stub, refusal}`, `refusal` being the row the review round records.
pub fn decide(lane: &str, bytes: u64, get: impl Fn(&str) -> Option<i64>) -> Result<Value, String> {
    let Some((_, declared)) = LANES.iter().find(|(slug, _)| *slug == lane) else {
        let names: Vec<&str> = LANES.iter().map(|(slug, _)| *slug).collect();
        return Err(format!(
            "--lane '{lane}' is not a reviewer lane: one of {}",
            names.join(", ")
        ));
    };
    let cap = resolve(lane, *declared, get);
    let estimated = estimate(bytes);
    let detail = refusal(lane, estimated, &cap);
    let refused = detail.as_ref().map(|_| {
        json!({
            "reviewer": lane,
            "reason": REFUSED_REASON,
            "estimated_tokens": estimated,
            "cap": cap.cap,
            "cap_source": cap.source.word(),
        })
    });
    Ok(json!({
        "lane": lane,
        "estimated_tokens": estimated,
        "cap": cap.cap,
        "cap_source": cap.source.word(),
        "cap_key": cap.key,
        "context_window_tokens": cap.window,
        "refused": detail.is_some(),
        "stub": detail.as_deref().map(|d| stub(lane, d)),
        "refusal": refused,
    }))
}

fn review_lane_cap(call: &CommandCall<'_>) -> Result<CommandOutput, String> {
    let lane = call
        .str("lane")
        .ok_or("--lane <slug> is required: the reviewer lane")?;
    let bytes = call
        .count("prompt_bytes")
        .ok_or("--prompt-bytes <n> is required: the review prompt's size in bytes")?;
    let settings = Settings::current();
    let verdict = decide(lane, bytes as u64, |key| settings.integer(key))?;
    let human = match verdict["stub"].as_str() {
        Some(stub) => format!("{stub}\n"),
        None => format!(
            "{lane} runs: {} estimated tokens, cap {}\n",
            verdict["estimated_tokens"], verdict["cap"]
        ),
    };
    Ok(answer(call, verdict, human, None))
}

pub fn declare(c: &mut ContributionsBuilder) {
    let lanes: Vec<&str> = LANES.iter().map(|(slug, _)| *slug).collect();
    c.command("review_lane_cap", |cmd| {
        cmd.description("Whether a cross-AI review lane may run on the review prompt: the lane's cap from review.max_prompt_tokens_per_reviewer.<lane>, review.max_prompt_tokens or 65% of its context window, against the prompt's estimated tokens (a quarter of its bytes); a prompt over the cap is refused, never trimmed. Answers lane, estimated_tokens, cap, cap_source, cap_key, context_window_tokens, refused, the stub a refused lane's review file holds, and the refusal row record_review takes")
            .arg("lane", |a| {
                a.one_of(&lanes)
                    .description("the reviewer lane's slug");
            })
            .arg("prompt_bytes", |a| {
                a.count().description(
                    "the review prompt's size in bytes, `specforge files stat <prompt> --pick '.entries[0].size'`",
                );
            })
            .handler(|call| run(call, review_lane_cap));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings<'a>(pairs: &'a [(&'a str, i64)]) -> impl Fn(&str) -> Option<i64> + 'a {
        move |key| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    fn check(lane: &str, tokens: u64, pairs: &[(&str, i64)]) -> Value {
        decide(lane, tokens * 4, settings(pairs)).unwrap()
    }

    #[test]
    fn a_prompt_over_the_declared_window_cap_is_refused() {
        let refused = check("claude", 130_001, &[]);
        assert_eq!(refused["refused"], true);
        assert_eq!(refused["cap"], 130_000);
        assert_eq!(refused["cap_source"], "context-window");
        assert_eq!(refused["context_window_tokens"], 200_000);
        assert_eq!(
            refused["cap_key"],
            Value::Null,
            "the declared window, no setting"
        );
        assert_eq!(
            refused["refusal"],
            json!({"reviewer": "claude", "reason": "prompt_exceeds_context", "estimated_tokens": 130_001,
                   "cap": 130_000, "cap_source": "context-window"})
        );
        let stub = refused["stub"].as_str().unwrap();
        assert!(
            stub.starts_with("claude review did not run: prompt exceeds this lane's context cap (estimated 130001 tokens exceeds the 130000-token cap for lane 'claude' (source: context-window, 200000-token context window); raise review.context_window_tokens.claude"),
            "{stub}"
        );
        // -1 is unset, as no setting is
        let unset = check(
            "claude",
            130_001,
            &[("review.context_window_tokens.claude", -1)],
        );
        assert_eq!(unset["cap"], 130_000);
        assert_eq!(unset["refused"], true);
    }

    #[test]
    fn a_prompt_equal_to_the_cap_runs() {
        let equal = check("claude", 130_000, &[]);
        assert_eq!(equal["refused"], false);
        assert_eq!(equal["stub"], Value::Null);
        assert_eq!(equal["refusal"], Value::Null);
        assert_eq!(check("claude", 129_999, &[])["refused"], false);
    }

    #[test]
    fn each_declared_window_gives_its_cap_and_the_others_none() {
        for (lane, cap) in [
            ("claude", 130_000),
            ("codex", 176_800),
            ("qwen", 85_196),
            ("kimi-code", 170_393),
        ] {
            assert_eq!(check(lane, 1, &[])["cap"], cap, "{lane}");
        }
        for lane in [
            "opencode",
            "cursor",
            "antigravity",
            "ollama",
            "lm_studio",
            "llama_cpp",
        ] {
            let uncapped = check(lane, 10_000_000, &[(&*window_key(lane), -1)]);
            assert_eq!(uncapped["cap"], Value::Null, "{lane}");
            assert_eq!(uncapped["cap_source"], "none", "{lane}");
            assert_eq!(uncapped["refused"], false, "{lane}");
        }
    }

    #[test]
    fn a_window_setting_of_zero_turns_the_cap_off() {
        let off = check(
            "claude",
            10_000_000,
            &[("review.context_window_tokens.claude", 0)],
        );
        assert_eq!(off["cap"], Value::Null);
        assert_eq!(off["refused"], false);
    }

    #[test]
    fn a_window_setting_gives_its_cap_from_the_setting() {
        let set = [("review.context_window_tokens.claude", 100_000)];
        let at = check("claude", 65_001, &set);
        assert_eq!(at["cap"], 65_000);
        assert_eq!(at["cap_source"], "context-window");
        assert_eq!(at["context_window_tokens"], 100_000);
        assert_eq!(at["cap_key"], "review.context_window_tokens.claude");
        assert_eq!(at["refused"], true);
        // a lane that declares no window takes one from the setting
        let opencode = check(
            "opencode",
            65_001,
            &[("review.context_window_tokens.opencode", 100_000)],
        );
        assert_eq!(opencode["cap"], 65_000);
        assert_eq!(opencode["refused"], true);
    }

    #[test]
    fn the_explicit_caps_come_first() {
        let lane = [
            ("review.max_prompt_tokens_per_reviewer.claude", 5_000),
            ("review.max_prompt_tokens", 7_000),
            ("review.context_window_tokens.claude", 1_000_000),
        ];
        let per = check("claude", 5_001, &lane);
        assert_eq!(
            (per["cap"].clone(), per["cap_source"].clone()),
            (json!(5_000), json!("lane"))
        );
        assert!(per["stub"].as_str().unwrap().ends_with(
            "raise review.max_prompt_tokens_per_reviewer.claude or set it to 0 to remove the cap)"
        ));
        // -1 and unset fall through to the global cap
        for pairs in [
            &lane[1..],
            &[
                ("review.max_prompt_tokens_per_reviewer.claude", -1),
                lane[1],
            ][..],
        ] {
            let global = check("claude", 7_001, pairs);
            assert_eq!(
                (global["cap"].clone(), global["cap_source"].clone()),
                (json!(7_000), json!("global"))
            );
            assert!(global["stub"].as_str().unwrap().ends_with(
                "raise review.max_prompt_tokens or set review.max_prompt_tokens_per_reviewer.claude)"
            ));
        }
        // a per-lane 0 is no cap: the lane runs however large the prompt
        let off = check(
            "claude",
            10_000_000,
            &[("review.max_prompt_tokens_per_reviewer.claude", 0), lane[1]],
        );
        assert_eq!(
            (
                off["cap"].clone(),
                off["cap_source"].clone(),
                off["refused"].clone()
            ),
            (json!(0), json!("lane"), json!(false))
        );
    }

    #[test]
    fn coderabbit_is_fed_no_prompt_so_nothing_caps_it() {
        let pairs = [
            ("review.max_prompt_tokens_per_reviewer.coderabbit", 10),
            ("review.max_prompt_tokens", 10),
        ];
        let lane = check("coderabbit", 10_000_000, &pairs);
        assert_eq!(
            (lane["cap"].clone(), lane["refused"].clone()),
            (Value::Null, json!(false))
        );
    }

    #[test]
    fn the_estimate_is_a_quarter_of_the_size_rounded_up() {
        assert_eq!(estimate(0), 0);
        assert_eq!(estimate(1), 1);
        assert_eq!(estimate(4), 1);
        assert_eq!(estimate(5), 2);
        assert_eq!(estimate(520_000), 130_000);
        assert_eq!(estimate(520_001), 130_001);
        // one byte over the 130,000-token cap's 520,000 bytes is refused
        let pairs = settings(&[]);
        assert_eq!(decide("claude", 520_000, &pairs).unwrap()["refused"], false);
        assert_eq!(decide("claude", 520_001, &pairs).unwrap()["refused"], true);
    }

    /// `[cap-counts-bytes]`: the size is the prompt's UTF-8 bytes, which equal upstream's UTF-16 length on ASCII text
    /// and are never fewer, so the estimate never falls below upstream's and an over-cap prompt is always refused.
    #[test]
    fn the_estimate_counts_bytes_never_fewer_than_upstreams_characters() {
        for text in [
            "plain ascii",
            "é",
            "日本語",
            "🎉 emoji",
            "mixed é 日 🎉 text\r\n",
        ] {
            let utf16 = text.encode_utf16().count() as u64;
            let bytes = text.len() as u64;
            assert!(estimate(bytes) >= utf16.div_ceil(4), "{text:?}");
            if text.is_ascii() {
                assert_eq!(estimate(bytes), utf16.div_ceil(4), "{text:?}");
            }
        }
    }

    #[test]
    fn an_unknown_lane_is_refused_by_name() {
        let refused = decide("gemini", 4, settings(&[])).unwrap_err();
        assert!(
            refused.contains("'gemini'") && refused.contains("kimi-code"),
            "{refused}"
        );
    }
}
