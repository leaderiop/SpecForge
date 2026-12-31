//! Pure functions the checks call; each is tested on literal input.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value;

use crate::baseline::{PATH as BASELINE, WarningCounts};

pub struct SpecVerdict {
    pub lines: Vec<String>,
    pub failed: bool,
    /// With `write`: the `specs` section lowered to today's counts (never raised, never with an error left).
    pub new_baseline: Option<WarningCounts>,
}

/// The spec checks' verdict (was `gate.sh:94-137`): errors per project, and every warning code whose count differs
/// from `baseline` (the `specs` section). `write` lowers the section and refuses when a count rose or an error remains.
pub fn spec_verdict(
    found: &BTreeMap<String, Vec<Value>>,
    baseline: &WarningCounts,
    write: bool,
) -> SpecVerdict {
    let mut lines = Vec::new();
    let mut failed = false;
    let mut counts = WarningCounts::new();
    let nothing = BTreeMap::new();
    for (project, diagnostics) in found {
        fn severity(d: &Value) -> Option<&str> {
            d["severity"].as_str()
        }
        let errors: Vec<&Value> = diagnostics
            .iter()
            .filter(|d| severity(d) == Some("Error"))
            .collect();
        // A machine warning is this machine's network, approvals or journal, not the project's: it is never counted
        // against the baseline, only named (ADR 0337 D7).
        let (mut warnings, mut machine): (BTreeMap<String, u64>, BTreeMap<String, u64>) =
            Default::default();
        for d in diagnostics
            .iter()
            .filter(|d| severity(d) == Some("Warning"))
        {
            let counted = if d["machine"] == true {
                &mut machine
            } else {
                &mut warnings
            };
            *counted
                .entry(d["code"].as_str().unwrap_or("?").to_string())
                .or_default() += 1;
        }
        lines.push(format!(
            "{project}: {} errors, {} warnings",
            errors.len(),
            warnings.values().sum::<u64>()
        ));
        if !machine.is_empty() {
            let named: Vec<String> = machine
                .iter()
                .map(|(code, n)| format!("{code} {n}"))
                .collect();
            lines.push(format!(
                "  {} machine warnings not judged: {}",
                machine.values().sum::<u64>(),
                named.join(", ")
            ));
        }
        for d in &errors {
            let span = &d["span"];
            lines.push(format!(
                "  {} {}:{}: {}",
                d["code"].as_str().unwrap_or("?"),
                span["file"].as_str().unwrap_or("?"),
                span["start_line"],
                d["message"].as_str().unwrap_or("")
            ));
        }
        failed |= !errors.is_empty();
        let allowed = baseline.get(project).unwrap_or(&nothing);
        let codes: BTreeSet<&str> = warnings
            .keys()
            .chain(allowed.keys())
            .map(String::as_str)
            .collect();
        for code in codes {
            let now = warnings.get(code).copied().unwrap_or(0);
            let was = allowed.get(code).copied().unwrap_or(0);
            if now > was {
                lines.push(format!(
                    "  {code} rose {was} -> {now}: fix the new warnings"
                ));
                failed = true;
            } else if now < was && !write {
                lines.push(format!(
                    "  {code} fell {was} -> {now}: lower it in {BASELINE} in the same commit (cargo gate baseline --only specs)"
                ));
                failed = true;
            }
        }
        if !warnings.is_empty() {
            counts.insert(project.clone(), warnings);
        }
    }
    let mut new_baseline = None;
    if write {
        if failed {
            lines.push(format!(
                "{BASELINE} not written: fix the errors and risen counts first"
            ));
        } else {
            new_baseline = Some(counts);
        }
    }
    SpecVerdict {
        lines,
        failed,
        new_baseline,
    }
}

/// How many failed requirements [`requirement_verdict`] names one by one before it counts the rest.
const FAILED_NAMED: usize = 10;

/// The requirement verdict (ADR 0374 D5): each `requirement` node of `export` (`specforge export --format graph
/// --kinds requirement`) and its computed `proof` (`@gsd/core`), a node with none counted under `none`. It fails
/// when there is no requirement, when none is `proven` (a test run with an empty result shows red) or when any is
/// `failed`, naming the first failed ones. It always prints `requirements proven: N of M` with the count of each
/// other state.
pub fn requirement_verdict(export: &Value) -> (Vec<String>, bool) {
    let mut states: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for node in export["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["kind"] == "requirement")
    {
        let state = node["fields"]["proof"].as_str().unwrap_or("none");
        states
            .entry(state)
            .or_default()
            .push(node["id"].as_str().unwrap_or(""));
    }
    let count = |state: &str| states.get(state).map_or(0, Vec::len);
    let total: usize = states.values().map(Vec::len).sum();
    let others: String = states
        .iter()
        .filter(|(state, _)| !matches!(**state, "proven" | "failed" | "not_run" | "no_test"))
        .map(|(state, ids)| format!(", {state} {}", ids.len()))
        .collect();
    let mut lines = vec![format!(
        "requirements proven: {} of {total} (failed {}, not_run {}, no_test {}{others})",
        count("proven"),
        count("failed"),
        count("not_run"),
        count("no_test"),
    )];
    let mut failed = false;
    if total == 0 {
        lines.push("no requirement in the export: the spec holds nothing to prove".to_string());
        failed = true;
    } else if count("proven") == 0 {
        lines.push(
            "no requirement is proven: no passing test names one (run `cargo gate full --only tests,guests,gsd,dogfood`)"
                .to_string(),
        );
        failed = true;
    }
    let failures = states.get("failed").map(Vec::as_slice).unwrap_or_default();
    for id in failures.iter().take(FAILED_NAMED) {
        lines.push(format!("{id} failed: a test that names it failed"));
    }
    if failures.len() > FAILED_NAMED {
        lines.push(format!("and {} more failed", failures.len() - FAILED_NAMED));
    }
    failed |= !failures.is_empty();
    (lines, failed)
}

/// The `executable` of `bin`'s compiler-artifact message in cargo's JSON output (the last one, when it was built
/// more than once).
pub fn executable_of(messages: &str, bin: &str) -> Option<PathBuf> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|m| m["reason"] == "compiler-artifact" && m["target"]["name"] == bin)
        .filter(|m| {
            m["target"]["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|k| k == "bin"))
        })
        .filter_map(|m| m["executable"].as_str().map(PathBuf::from))
        .next_back()
}

/// Whether a crate's sources hold a doctest rustdoc runs on the host `host` (its target triple; `None` when it is not
/// known), as was `gate.sh:54-66`'s awk: a `///` or `//!` fence opening with attributes rustdoc runs ([`runs`]: none,
/// or `compile_fail,E0308` and the like). A closing fence never reopens.
pub fn has_runnable_doctest(sources: &[&str], host: Option<&str>) -> bool {
    sources.iter().any(|source| {
        let mut open = false;
        source.lines().any(|line| {
            let Some(after) = fence_language(line) else {
                return false;
            };
            if open {
                open = false;
                return false;
            }
            open = true;
            runs(after, host)
        })
    })
}

/// Whether rustdoc runs a block whose fence holds `info` on the host `host`, its attributes read as rustdoc 1.98 reads
/// them (its `TagIterator` and `LangString::parse`).
///
/// The words ([`words`]): a separator is a space, a tab or a `,`; a word is letters, digits, `_`, `-` and `:`, or a
/// `"…"` string; a `(…)` is a comment, read as nothing, and ends the word before it; a `{…}` block holds classes
/// (`.foo`) and `key=value` attributes, which are no word, and a `{` drops the word it ends (`text{.foo}` is the class
/// alone). Any other character, an unclosed block, string or comment, or a key with no `=` or no value is an error, and
/// a fence with an error is no Rust.
///
/// The block is Rust when it saw no other word, or saw a Rust one, and no `custom`. `rust` makes it Rust wherever it
/// stands; `compile_fail`, `test_harness` and `standalone_crate` make it Rust if no other word came before, and keep an
/// earlier `rust`; `no_run`, `should_panic`, `ignore` and an `ignore-<target>` set it to whether no other word came
/// before, so one after `rust` and another word takes the `rust` back (`rust,text,no_run` is no doctest); an
/// `edition…` and a `rust<edition>` of an edition rustc knows (`rust2021`, `rustfuture`) are neither; `custom` makes
/// it no Rust; any other word (another language, `Rust`, an error code like `E0308`, `rust2027`) is other.
///
/// `ignore` leaves the block untested. An `ignore-<target>` replaces it (`ignore-x,ignore` runs where `x` is not in the
/// target) and leaves the block untested on a host whose target triple holds `<target>`: on `aarch64-apple-darwin`,
/// `ignore-darwin`, `ignore-apple` and `ignore-aarch64`, not `ignore-macos` or `ignore-windows`; an empty `ignore-` on
/// every host. So a crate's doctests depend on the host, and with no host known a block an `ignore-<target>` might
/// leave untested counts as run, so its crate is selected.
fn runs(info: &str, host: Option<&str>) -> bool {
    let Some(words) = words(info) else {
        return false;
    };
    let (mut rust, mut other, mut custom, mut ignore_all) = (false, false, false, false);
    let mut targets: Vec<&str> = Vec::new();
    for word in words {
        match word {
            "rust" => rust = true,
            "custom" => custom = true,
            "compile_fail" | "test_harness" | "standalone_crate" => rust |= !other,
            "no_run" | "should_panic" => rust = !other,
            "ignore" => {
                ignore_all = true;
                rust = !other;
            }
            _ if word.starts_with("ignore-") => {
                targets.push(&word["ignore-".len()..]);
                rust = !other;
            }
            _ if word.starts_with("edition") => {}
            _ if word
                .strip_prefix("rust")
                .is_some_and(|edition| EDITIONS.contains(&edition)) => {}
            _ => other = true,
        }
    }
    let ignored = match host {
        _ if targets.is_empty() => ignore_all,
        Some(host) => targets.iter().any(|target| host.contains(target)),
        None => targets.contains(&""),
    };
    !custom && (rust || !other) && !ignored
}

/// The editions rustc 1.98 knows, as a `rust<edition>` attribute names them.
const EDITIONS: [&str; 5] = ["2015", "2018", "2021", "2024", "future"];

/// The words of a fence's `info`, as rustdoc's `TagIterator` reads them ([`runs`]), classes, attributes and comments
/// left out; `None` on an error.
fn words(info: &str) -> Option<Vec<&str>> {
    let separator = |c: char| matches!(c, ' ' | ',' | '\t');
    let bare = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':');
    let mut chars = info.char_indices().peekable();
    let mut words = Vec::new();
    let mut in_block = false;
    loop {
        while chars.next_if(|&(_, c)| separator(c)).is_some() {}
        let Some((start, c)) = chars.next() else {
            return (!in_block).then_some(words);
        };
        if in_block {
            match c {
                '}' => in_block = false,
                '.' => {
                    let mut empty = true;
                    while chars.next_if(|&(_, c)| bare(c)).is_some() {
                        empty = false;
                    }
                    if empty || !ends_a_token(chars.peek()) {
                        return None;
                    }
                }
                '"' | '_' | 'a'..='z' | 'A'..='Z' | '0'..='9' => {
                    // A key (a word or a string), `=`, and a value (a word or a string).
                    if c == '"' {
                        quoted(&mut chars)?;
                    } else {
                        while chars.next_if(|&(_, c)| bare(c)).is_some() {}
                    }
                    chars.next_if(|&(_, c)| c == '=')?;
                    match chars.next() {
                        Some((_, '"')) => {
                            quoted(&mut chars)?;
                        }
                        Some((_, c)) if bare(c) => {
                            while chars.next_if(|&(_, c)| bare(c)).is_some() {}
                        }
                        _ => return None,
                    }
                    if !ends_a_token(chars.peek()) {
                        return None;
                    }
                }
                _ => return None,
            }
            continue;
        }
        match c {
            '"' => {
                let end = quoted(&mut chars)?;
                words.push(&info[start + 1..end]);
            }
            '{' => in_block = true,
            '(' => comment(&mut chars)?,
            _ if bare(c) => {
                let mut end = info.len();
                while let Some(&(at, c)) = chars.peek() {
                    if separator(c) || c == '(' {
                        end = at;
                        break;
                    }
                    chars.next();
                    if c == '{' {
                        // A `{` right after a word opens a block, and the word is dropped.
                        in_block = true;
                        end = start;
                        break;
                    }
                    if !bare(c) {
                        return None;
                    }
                }
                if end > start {
                    words.push(&info[start..end]);
                }
            }
            _ => return None,
        }
    }
}

/// Whether what follows a class or an attribute in a `{…}` block ends it: a `}`, a separator, or the end.
fn ends_a_token(next: Option<&(usize, char)>) -> bool {
    next.is_none_or(|&(_, c)| matches!(c, '}' | ' ' | ',' | '\t'))
}

/// Past a `"…"` string whose opening quote was read: the byte where its closing quote stands; `None` when it has none.
fn quoted(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>) -> Option<usize> {
    chars.find(|&(_, c)| c == '"').map(|(at, _)| at)
}

/// Past a `(…)` comment whose opening parenthesis was read, to its first `)`; `None` when it has none.
fn comment(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>) -> Option<()> {
    chars.find(|&(_, c)| c == ')').map(|_| ())
}

/// The text after the backticks of a doc-comment fence line (`/// ```rust` gives `rust`).
fn fence_language(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches([' ', '\t']).strip_prefix("//")?;
    let rest = rest.strip_prefix('/').or_else(|| rest.strip_prefix('!'))?;
    rest.trim_start_matches([' ', '\t']).strip_prefix("```")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every fence rustdoc 1.98.1 was asked about (`cargo test --doc` on a scratch crate on aarch64-apple-darwin:
    /// S/232rr13/fences, S/rr232n/fences and S/232rr14/fences), 141 of them, as it read each: runs, or
    /// not (no doctest, or ignored).
    const READINGS: &[(&str, bool)] = &[
        ("", true),
        ("rust", true),
        ("rust,text", true),
        ("text,rust", true),
        ("E0308,rust", true),
        ("no_run", true),
        ("no_run,text", true),
        ("compile_fail", true),
        ("compile_fail,E0308", true),
        ("compile_fail, E0603", true),
        ("compile_fail,E0308x", true),
        ("should_panic", true),
        ("should_panic,edition2021", true),
        ("test_harness", true),
        ("standalone_crate", true),
        ("rust,no_run", true),
        ("edition", true),
        ("edition2021", true),
        ("ignore-windows", true),
        ("ignore-macos", true),
        ("ignore-windows,text", true),
        ("text", false),
        ("json", false),
        ("custom", false),
        ("E0308", false),
        ("E0308x", false),
        ("text,E0308", false),
        ("text,compile_fail,E0308", false),
        ("foo,no_run", false),
        ("text,standalone_crate", false),
        ("text,ignore-windows", false),
        ("text,edition2021", false),
        ("edition2021,text", false),
        ("ignore", false),
        ("ignore,text", false),
        ("text,ignore", false),
        ("rust,ignore", false),
        ("compile_fail,ignore", false),
        ("bash block runs as words", false),
        ("rust,text,no_run", false),
        ("text,rust,no_run", false),
        ("rust,text,should_panic", false),
        ("text,rust,should_panic", false),
        ("rust,text,ignore-windows", false),
        ("rust2021", true),
        ("rust2018,text", false),
        ("{.foo}", true),
        ("rust,{.foo}", true),
        ("{.foo},text", false),
        (".foo", false),
        ("text no_run rust", true),
        ("rust,text,compile_fail", true),
        ("rust,text,test_harness", true),
        ("rust,text,standalone_crate", true),
        ("rust2015", true),
        ("rust2024", true),
        ("rust2021,text", false),
        ("text,rust2021", false),
        ("{.foo .bar}", true),
        ("{ .foo }", true),
        ("rust {.foo}", true),
        ("{.foo} rust,text", true),
        ("rust,ignore,text", false),
        ("no_run,rust,text", true),
        ("should_panic,text,rust", true),
        ("E0308,compile_fail", false),
        ("rust2027", false),
        ("rustfuture", true),
        ("rust2030", false),
        ("edition2027,rust,text", true),
        ("rust{.foo}", true),
        ("{.foo}text", false),
        ("text{.foo}", true),
        ("{class=foo}", true),
        ("{key=value}", true),
        ("{.foo", false),
        (".foo}", false),
        ("{rust}", false),
        ("{ rust }", false),
        ("text,{rust}", false),
        ("Rust", false),
        ("RUST", false),
        (",rust", true),
        ("rust,", true),
        ("rust;text", false),
        ("compile_fail,text,should_panic", false),
        ("test_harness,text", true),
        ("standalone_crate,text,no_run", false),
        ("ignore-windows,rust,text", true),
        ("custom,rust", false),
        ("rust\u{3000}x", false),
        ("text\u{3000}rust", false),
        ("rust\u{a0}x", false),
        ("compile-fail", false),
        ("should-panic", false),
        ("no-run", false),
        ("compile_fail,E0308,text", true),
        ("text,compile_fail", false),
        ("rust,E0308", true),
        ("edition2018 rust2021 text", false),
        ("ignore-", false),
        ("ignore-x,ignore", true),
        ("no_run,ignore-x,text", true),
        ("{.foo} {.bar}", true),
        ("{.a}{.b}", true),
        ("rust,text,ignore", false),
        ("standalone_crate,rust,text,should_panic", false),
        ("rust,text,compile_fail,no_run", false),
        ("ignore-darwin", false),
        ("ignore-apple", false),
        ("ignore-aarch64", false),
        ("ignore-x,ignore-darwin", false),
        ("text,ignore-darwin", false),
        ("ignore (needs net)", false),
        ("rust (comment)", true),
        ("(comment)", true),
        ("text (c)", false),
        ("\"rust\"", true),
        ("rust,\"text\"", true),
        ("{key=\"v w\"}", true),
        ("{\"k\"=v}", true),
        ("{.a .b}rust", true),
        ("rust{", false),
        ("x:y", false),
        ("rust x:y", true),
        ("{key=}", false),
        ("{=v}", false),
        ("rust ,, text", true),
        ("{ .foo key=v }", true),
        ("\"text\"", false),
        ("text (rust)", false),
        ("(x", false),
        ("rust (a) text", true),
        ("rust(x)", true),
        ("text(x)", false),
        ("\"text", false),
        ("te\"xt\"", false),
        ("(a)(b)", true),
        ("rust (a (b) c)", false),
        ("{.a (c)}", false),
        ("ignore (x),text", false),
    ];

    #[test]
    fn a_fence_runs_where_rustdoc_runs_it() {
        let host = Some("aarch64-apple-darwin");
        let wrong: Vec<String> = READINGS
            .iter()
            .filter(|(fence, read)| runs(fence, host) != *read)
            .map(|(fence, read)| {
                format!(
                    "```{fence}: rustdoc {}",
                    if *read { "runs" } else { "does not" }
                )
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        // Through the crate's sources: a fence that runs marks the crate, a closing fence opens nothing, a plain comment
        // is no doc comment.
        for (fence, read) in READINGS {
            let source =
                format!("/// Doc.\n/// ```{fence}\n/// let a = 1;\n/// ```\nfn f() {{}}\n");
            assert_eq!(has_runnable_doctest(&[&source], host), *read, "```{fence}");
        }
        assert!(!has_runnable_doctest(
            &["/// ```text\n/// x\n/// ```\n"],
            host
        ));
        assert!(!has_runnable_doctest(&["// ```\n// x\n// ```\n"], host));
        assert!(!has_runnable_doctest(&[], host));
    }

    /// An `ignore-<target>` reads the host's target triple, as rustdoc does: what `aarch64-apple-darwin` leaves untested
    /// another host runs, and the other way round; with no host known, only an empty `ignore-` is untested.
    #[test]
    fn an_ignore_target_is_matched_against_the_host_triple() {
        let linux = Some("x86_64-unknown-linux-gnu");
        let mac = Some("aarch64-apple-darwin");
        for (fence, on_mac, on_linux, unknown) in [
            ("ignore-darwin", false, true, true),
            ("ignore-linux", true, false, true),
            ("ignore-x86_64", true, false, true),
            ("ignore-x,ignore", true, false, true),
            ("ignore-windows", true, true, true),
            ("ignore-", false, false, false),
            ("ignore", false, false, false),
        ] {
            assert_eq!(runs(fence, mac), on_mac, "{fence} on mac");
            assert_eq!(runs(fence, linux), on_linux, "{fence} on linux");
            assert_eq!(runs(fence, None), unknown, "{fence} on no host");
        }
    }

    use serde_json::json;

    fn allowed(entries: &[(&str, &str, u64)]) -> WarningCounts {
        let mut counts = WarningCounts::new();
        for &(project, code, n) in entries {
            counts
                .entry(project.to_string())
                .or_default()
                .insert(code.to_string(), n);
        }
        counts
    }

    fn found(project: &str, diagnostics: Value) -> BTreeMap<String, Vec<Value>> {
        BTreeMap::from([(project.to_string(), diagnostics.as_array().unwrap().clone())])
    }

    fn warnings(code: &str, count: usize) -> Value {
        Value::Array(vec![
            json!({"severity": "Warning", "code": code, "message": "m"});
            count
        ])
    }

    #[test]
    fn a_warning_that_rose_fails_and_one_that_fell_asks_for_the_baseline() {
        // §3.3: W003 1 -> 2 failed in gate.sh and passed in CI.
        let baseline = allowed(&[(".", "W003", 1)]);
        let rose = spec_verdict(&found(".", warnings("W003", 2)), &baseline, false);
        assert!(rose.failed);
        assert!(
            rose.lines
                .contains(&"  W003 rose 1 -> 2: fix the new warnings".to_string()),
            "{:?}",
            rose.lines
        );

        let fell = spec_verdict(&found(".", warnings("W003", 0)), &baseline, false);
        assert!(fell.failed);
        assert!(
            fell.lines
                .iter()
                .any(|l| l.contains("W003 fell 1 -> 0: lower it in gate/baseline.json in the same commit (cargo gate baseline --only specs)"))
        );

        let same = spec_verdict(&found(".", warnings("W003", 1)), &baseline, false);
        assert!(!same.failed && same.new_baseline.is_none());

        // `write` lowers a fallen count, drops a project with none, and refuses after a rise.
        let lowered = spec_verdict(&found(".", warnings("W003", 0)), &baseline, true);
        assert!(!lowered.failed);
        assert_eq!(lowered.new_baseline, Some(WarningCounts::new()));
        let refused = spec_verdict(&found(".", warnings("W003", 2)), &baseline, true);
        assert!(refused.failed && refused.new_baseline.is_none());
        assert!(refused.lines.last().unwrap().contains("not written"));
    }

    #[test]
    fn machine_warnings_stay_out_of_the_baseline() {
        let baseline = allowed(&[(".", "W003", 1)]);
        let diagnostics = json!([
            {"severity": "Warning", "code": "W003", "message": "m"},
            {"severity": "Warning", "code": "checks/W172", "message": "m", "machine": true},
            {"severity": "Warning", "code": "checks/W172", "message": "m", "machine": true},
        ]);
        let verdict = spec_verdict(&found(".", diagnostics), &baseline, true);
        assert!(!verdict.failed, "{:?}", verdict.lines);
        assert_eq!(
            verdict.new_baseline,
            Some(baseline),
            "the project's counts are as they were"
        );
        assert_eq!(
            verdict.lines,
            [
                ".: 0 errors, 1 warnings",
                "  2 machine warnings not judged: checks/W172 2"
            ]
        );
    }

    #[test]
    fn an_error_fails_the_spec_checks_whatever_the_baseline() {
        let error = json!([{"severity": "Error", "code": "E001", "message": "boom",
                            "span": {"file": "a.spec", "start_line": 7}}]);
        let verdict = spec_verdict(&found("p", error), &WarningCounts::new(), false);
        assert!(verdict.failed);
        assert!(
            verdict.lines.contains(&"  E001 a.spec:7: boom".to_string()),
            "{:?}",
            verdict.lines
        );
        let written = spec_verdict(
            &found("p", json!([{"severity": "Error", "code": "E001"}])),
            &WarningCounts::new(),
            true,
        );
        assert!(written.failed && written.new_baseline.is_none());
    }

    /// The requirement nodes of the fixture's real export (`xtask/tests/fixtures/requirement-links` collected through
    /// `rust-cargo`, `rust-source` and `rust-test`), cut to `id`, `kind` and `fields.proof`.
    fn tracer_export() -> Value {
        json!({"nodes": [
            {"id": "TRACER-01", "kind": "requirement", "fields": {"proof": "proven"}},
            {"id": "TRACER-02", "kind": "requirement", "fields": {"proof": "proven"}},
            {"id": "TRACER-03", "kind": "requirement", "fields": {"proof": "no_test"}},
        ]})
    }

    #[test]
    fn requirement_verdict_fails_an_export_with_no_requirement() {
        let decision = json!({"nodes": [{"id": "D-001", "kind": "decision", "fields": {}}]});
        for export in [json!({"nodes": []}), json!({}), decision] {
            let (lines, failed) = requirement_verdict(&export);
            assert!(failed, "{lines:?}");
            assert!(
                lines[1].starts_with("no requirement in the export"),
                "{lines:?}"
            );
        }
    }

    #[test]
    fn requirement_verdict_fails_when_none_is_proven() {
        let export = json!({"nodes": [
            {"id": "A-01", "kind": "requirement", "fields": {}},
            {"id": "A-02", "kind": "requirement", "fields": {"proof": "no_test"}},
        ]});
        let (lines, failed) = requirement_verdict(&export);
        assert!(failed);
        assert_eq!(
            lines[0],
            "requirements proven: 0 of 2 (failed 0, not_run 0, no_test 1, none 1)"
        );
        assert!(
            lines[1].starts_with("no requirement is proven"),
            "{lines:?}"
        );
    }

    #[test]
    fn requirement_verdict_fails_a_failed_requirement_and_names_it() {
        let mut export = tracer_export();
        export["nodes"][1]["fields"]["proof"] = json!("failed");
        let (lines, failed) = requirement_verdict(&export);
        assert!(failed);
        assert_eq!(
            lines,
            [
                "requirements proven: 1 of 3 (failed 1, not_run 0, no_test 1)",
                "TRACER-02 failed: a test that names it failed",
            ]
        );
    }

    #[test]
    fn requirement_verdict_names_ten_failed_and_counts_the_rest() {
        let mut nodes =
            vec![json!({"id": "OK-01", "kind": "requirement", "fields": {"proof": "proven"}})];
        nodes.extend((1..=12).map(|n| {
            json!({"id": format!("BAD-{n:02}"), "kind": "requirement", "fields": {"proof": "failed"}})
        }));
        let (lines, failed) = requirement_verdict(&json!({ "nodes": nodes }));
        assert!(failed);
        assert_eq!(lines.len(), 1 + 10 + 1, "{lines:?}");
        assert_eq!(lines.last().unwrap(), "and 2 more failed");
    }

    #[test]
    fn requirement_verdict_passes_the_fixtures_export() {
        let (lines, failed) = requirement_verdict(&tracer_export());
        assert!(!failed, "{lines:?}");
        assert_eq!(
            lines,
            ["requirements proven: 2 of 3 (failed 0, not_run 0, no_test 1)"]
        );
    }

    #[test]
    fn the_specforge_binary_is_where_cargo_says() {
        // §3.4: gate.sh assumed target/debug/specforge; cargo builds into CARGO_TARGET_DIR.
        let messages = [
            r#"{"reason":"compiler-artifact","target":{"name":"specforge","kind":["bin"]},"executable":"/elsewhere/targets/p04/debug/specforge"}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"specforge","kind":["lib"]},"executable":null}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"other","kind":["bin"]},"executable":"/x/other"}"#,
            r#"{"reason":"build-finished","success":true}"#,
            "not json",
        ]
        .join("\n");
        assert_eq!(
            executable_of(&messages, "specforge"),
            Some(PathBuf::from("/elsewhere/targets/p04/debug/specforge"))
        );
        assert_eq!(executable_of(&messages, "missing"), None);
    }
}
