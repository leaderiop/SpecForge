//! `version_at_least --version <text> --min <x.y.z>`: whether a program's version text names at least a minimum,
//! the gate `/gsd-ultraplan-phase` puts on `claude --version` (ADR 0343 D2: the comparison is an answer, not a shell
//! `sort -V`).
//!
//! The version is the first run of three dot-separated decimal integers in the text, as upstream's
//! `grep -Eo '[0-9]+\.[0-9]+\.[0-9]+' | head -n1` takes it, and the three parts compare as numbers of any length,
//! as `sort -V` orders them. Any text answers (one with no version answers `found: null`); a minimum that is not
//! `x.y.z` is refused by name. The text is matched by hand, as the component links no regex engine.

use std::cmp::Ordering;

use serde_json::{Value, json};
use specforge_extension_sdk::prelude::*;

use super::support::{answer, run};

/// The end of the digit run of `s` that starts at `at`, if one starts there.
fn digits(s: &[u8], at: usize) -> Option<usize> {
    let end = at + s[at..].iter().take_while(|b| b.is_ascii_digit()).count();
    (end > at).then_some(end)
}

/// The end of `digits.digits.digits` starting at `at`, if one starts there.
fn triple(s: &[u8], at: usize) -> Option<usize> {
    let mut end = digits(s, at)?;
    for _ in 0..2 {
        if s.get(end) != Some(&b'.') {
            return None;
        }
        end = digits(s, end + 1)?;
    }
    Some(end)
}

/// The first `x.y.z` of `text`, leftmost as a regex finds it.
pub fn first_version(text: &str) -> Option<&str> {
    let s = text.as_bytes();
    let mut at = 0;
    while at < s.len() {
        if let Some(end) = triple(s, at) {
            return Some(&text[at..end]);
        }
        // every later start in the digit run that failed here fails on the same suffix: start past it
        at = digits(s, at).unwrap_or(at + 1);
    }
    None
}

/// Two decimal integers of any length, by value.
fn numeric(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// Two `x.y.z` versions, part by part as numbers.
fn compare(a: &str, b: &str) -> Ordering {
    a.split('.')
        .zip(b.split('.'))
        .map(|(x, y)| numeric(x, y))
        .find(|o| o.is_ne())
        .unwrap_or(Ordering::Equal)
}

/// The answer for `text` against `min`: `{found, minimum, at_least}`, or the refusal of a minimum that is not `x.y.z`.
pub fn at_least(text: &str, min: &str) -> Result<Value, String> {
    if triple(min.as_bytes(), 0) != Some(min.len()) {
        return Err(format!(
            "--min `{min}` is not a version of three dot-separated numbers (x.y.z)"
        ));
    }
    let found = first_version(text);
    Ok(json!({
        "found": found,
        "minimum": min,
        "at_least": found.is_some_and(|v| compare(v, min).is_ge()),
    }))
}

fn version_at_least(call: &CommandCall<'_>) -> Result<CommandOutput, String> {
    let min = call
        .str("min")
        .ok_or("--min <x.y.z> is required: the minimum version")?;
    // an absent text is an empty one: it names no version, an answer and not a refusal
    let verdict = at_least(call.str("version").unwrap_or(""), min)?;
    let human = format!("{}\n", verdict["at_least"]);
    Ok(answer(call, verdict, human, None))
}

pub fn declare(c: &mut ContributionsBuilder) {
    c.command("version_at_least", |cmd| {
        cmd.description("Whether a program's version text names at least a minimum version: the first x.y.z of the text, compared part by part as numbers; answers found (null when the text names none), minimum and at_least")
            .arg("version", |a| {
                a.description("the text a program printed for its version, such as Claude Code's version line");
            })
            .arg("min", |a| {
                a.description("the minimum version, x.y.z");
            })
            .handler(|call| run(call, version_at_least));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(text: &str, min: &str) -> Value {
        at_least(text, min).unwrap()
    }

    /// A long digit run with no version in it is crossed once: 200,000 digits take well under a second, where a search
    /// that restarted at every digit took quadratic time.
    #[test]
    fn a_long_digit_run_is_read_in_linear_time() {
        let text = format!("{}.1 then 1.2.3", "9".repeat(200_000));
        let started = std::time::Instant::now();
        assert_eq!(first_version(&text), Some("1.2.3"));
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(1), "{took:?}");
    }

    #[test]
    fn a_newer_version_in_a_text_is_at_least_the_minimum() {
        assert_eq!(
            check("2.1.3 (Claude Code)", "2.1.0"),
            json!({"found": "2.1.3", "minimum": "2.1.0", "at_least": true})
        );
    }

    #[test]
    fn an_equal_version_is_at_least_the_minimum() {
        assert_eq!(check("2.1.0", "2.1.0")["at_least"], true);
    }

    #[test]
    fn an_older_version_is_not() {
        assert_eq!(check("2.0.9", "2.1.0")["at_least"], false);
        assert_eq!(check("2.1.90 (Claude Code)", "2.1.91")["at_least"], false);
    }

    #[test]
    fn parts_compare_as_numbers_not_text() {
        assert_eq!(check("10.0.0", "9.9.9")["at_least"], true);
        assert_eq!(check("2.1.100", "2.1.91")["at_least"], true);
        assert_eq!(check("2.01.0", "2.1.0")["at_least"], true);
        // longer than any machine integer, still by value
        assert_eq!(
            check("99999999999999999999999.0.0", "99999999999999999999998.9.9")["at_least"],
            true
        );
    }

    #[test]
    fn a_text_with_no_version_answers_none() {
        for text in ["", "Claude Code", "2.1", "v.1.2", "1..2.3"] {
            assert_eq!(
                check(text, "2.1.0"),
                json!({"found": null, "minimum": "2.1.0", "at_least": false}),
                "{text:?}"
            );
        }
    }

    #[test]
    fn the_first_version_is_taken_as_grep_finds_it() {
        assert_eq!(first_version("v12.3.4.5"), Some("12.3.4"));
        assert_eq!(first_version("a1.2.x then 3.4.5 and 6.7.8"), Some("3.4.5"));
        assert_eq!(first_version("1..2.3.4"), Some("2.3.4"));
        assert_eq!(first_version("build 7 of 2.1.91"), Some("2.1.91"));
    }

    #[test]
    fn a_minimum_that_is_not_x_y_z_is_refused_by_name() {
        for min in ["", "2.1", "2.1.0.1", "v2.1.0", "2.1.x", " 2.1.0"] {
            let refused = at_least("2.1.3", min).unwrap_err();
            assert!(refused.contains(&format!("`{min}`")), "{min:?}: {refused}");
        }
    }
}
