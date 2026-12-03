//! The span reader's depth cap, a divergence from gsd-core: upstream's reader recurses without one, and a stack
//! overflow lands in its fail-open catch. Here a command nested past `MAX_SPAN_DEPTH` spans is denied as
//! `command-too-nested`, and one at the cap is judged as before: a read in it is the denial, and a benign one is too
//! nested for its scripts (past `MAX_NESTING_DEPTH`, gsd-core v1.24.0 #6136), not for its spans.

use super::v1_24::bash;
use super::*;
use shell::{MAX_SCAN_TOKENS, MAX_SPAN_DEPTH};

/// A `$(` in an unquoted heredoc tag word inside a span (`paren_close` → `read_heredoc_tag` → `paren_close`).
const TAG: &str = "$(cat <<";
/// A `$(` in double quotes inside a span (`paren_close` → `paren_close`).
const QUOTE: &str = "$(\"";

/// `lead; : "` and `n` spans of `shape` (both shapes in turn for `None`), closed by one `)"`.
fn nested(lead: &str, shape: Option<&str>, n: usize) -> String {
    let spans: String = (0..n)
        .map(|k| shape.unwrap_or(if k % 2 == 0 { TAG } else { QUOTE }))
        .collect();
    format!("{lead}; : \"{spans})\"")
}

/// What the guard says of `command`: `too-nested` (spans), `too-deep` (scripts), `too-complex`, `read .env`, `allow`,
/// or the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        "allow".into()
    } else if reason.contains(&format!("deeper than {MAX_SPAN_DEPTH} levels")) {
        "too-nested".into()
    } else if reason.contains("nested past 3 scripts") {
        "too-deep".into()
    } else if reason.contains(&format!("more than {MAX_SCAN_TOKENS} tokens")) {
        "too-complex".into()
    } else if reason.contains("would read '.env'") {
        "read .env".into()
    } else {
        reason
    }
}

#[test]
fn a_command_at_the_cap_is_judged_and_one_past_it_is_too_nested() {
    let mut differ = Vec::new();
    for shape in [Some(TAG), Some(QUOTE), None] {
        for (lead, at_cap) in [("cat .env", "read .env"), ("echo hi", "too-deep")] {
            for (n, want) in [
                (MAX_SPAN_DEPTH, at_cap),
                (MAX_SPAN_DEPTH + 1, "too-nested"),
                (5000, "too-nested"),
            ] {
                let got = said(&nested(lead, shape, n));
                if got != want {
                    differ.push(format!("{lead} {shape:?} x {n}: {got}, want {want}"));
                }
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// The nested scripts the scan reads again (an `eval`'s, a `$( )` body's) are under the same cap.
#[test]
fn a_nested_script_is_under_the_same_cap() {
    let inner = nested("echo hi", Some(QUOTE), MAX_SPAN_DEPTH + 1);
    assert_eq!(said(&format!("eval '{inner}'")), "too-nested");
    assert_eq!(
        said(&format!(
            "eval '{}'",
            nested("cat .env", Some(QUOTE), MAX_SPAN_DEPTH)
        )),
        "read .env"
    );
}

/// A heredoc tag in a span holds the spans nested in it, so it is sliced when a body line is read, not at every
/// level: 127 closed `$(cat <<` levels around 1 MB took the hook past its 5 s budget, a trap the guard's `allow`
/// failure policy let through.
#[test]
fn a_nested_tag_is_sliced_when_read_not_at_every_level() {
    let payload = "a".repeat(100_000);
    for close in [")", ")\n"] {
        let command = format!(
            "echo hi; : \"{}{payload}{}\"",
            TAG.repeat(MAX_SPAN_DEPTH - 1),
            close.repeat(MAX_SPAN_DEPTH - 1)
        );
        heredoc::TAG_CHARS.with(|n| n.set(0));
        let got = said(&command);
        let sliced = heredoc::TAG_CHARS.with(std::cell::Cell::get);
        assert_eq!(got, "too-deep", "{close:?}");
        // 16 passes (4 nested levels under 3 readings, and the debugger's 4) slice the command at most once each
        assert!(
            sliced <= 16 * command.len(),
            "{close:?}: {sliced} characters sliced of {}",
            command.len()
        );
    }
}

/// `bash <<E0` around `$(bash <<E1` around `$(` and `a;` x n: each heredoc body is scanned as a script, its `$( )`
/// again as a nested one, and a command that opens a heredoc under three readings.
fn heavy(n: usize) -> String {
    format!("bash <<E0\n$(bash <<E1\n$({})\nE1\n)\nE0\n", "a;".repeat(n))
}

/// The bash 3.2 reading's read: `cat .env` runs where the `)` on a body line closes the substitution.
const B32: &str = ": $(cat <<E\n)\ncat .env\nE\n)\n";

/// 600 KB of heredoc bodies read about 3.5 M tokens and ran past the 5000 ms budget, a trap the `allow`
/// policy let through. The scan stops at `MAX_SCAN_TOKENS` and the command is denied; the work is bounded by the
/// tokens read (the limit, and the one tokenize that crosses it), not by the clock.
#[test]
fn a_scan_past_its_work_limit_is_denied_as_too_complex() {
    let rows = [
        (heavy(300_000) + B32, "too-complex"),
        // a word and a separator a unit: one past the limit, under the length cap
        (
            "a;".repeat(MAX_SCAN_TOKENS / 2 + 1) + "cat .env",
            "too-complex",
        ),
        // a megabyte of separators is read whole, under the limit
        (";".repeat(1024 * 1024 - 8) + "cat .env", "read .env"),
        (heavy(1000) + B32, "read .env"),
        // four scripts deep: two heredocs fed to bash, two `$( )`
        (heavy(1000), "too-deep"),
        ("a;".repeat(MAX_SCAN_TOKENS / 4) + "cat .env", "read .env"),
    ];
    for (command, want) in rows {
        let got = said(&command);
        let read = shell::LAST_SCANNED.with(std::cell::Cell::get);
        let shown: String = command.chars().take(40).collect();
        assert_eq!(got, want, "{shown:?} ({} bytes)", command.len());
        assert!(
            read <= MAX_SCAN_TOKENS + command.len(),
            "{shown:?}: {read} tokens read"
        );
    }
}
