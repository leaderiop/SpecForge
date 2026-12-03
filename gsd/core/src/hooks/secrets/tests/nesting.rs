//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #6136 ("a body nested past MAX_NESTING_DEPTH is denied by name, never allowed unscanned"): a
//! script nested past three levels is not read, so the command is denied as too nested, unless a read found elsewhere
//! in it is the denial; an empty body past the limit holds nothing to read. Upstream names the denial
//! `nesting-too-deep`, ours `command-too-nested` (`[nesting-code]`).

use super::super::{debugger, rereaders};
use super::v1_24::bash;
use super::*;

/// What the guard says of `command`: `read <file>`, `spawn`, `too-nested`, `allow`, or the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        return "allow".into();
    }
    if let Some((_, rest)) = reason.split_once("would read '") {
        return format!("read {}", rest.split('\'').next().unwrap_or_default());
    }
    if reason.contains("'--agent gsd-debugger'") {
        "spawn".into()
    } else if reason.contains("nested past 3 scripts") {
        "too-nested".into()
    } else {
        reason
    }
}

/// A JSON string, as upstream's tests quote a nested script (`JSON.stringify`).
fn quoted(inner: &str) -> String {
    serde_json::to_string(inner).expect("a string is JSON")
}

/// One way of nesting a body one level deeper.
type Wrap = fn(&str) -> String;

/// Upstream's ways of nesting a body (`wrap`), by name.
const WRAPPERS: [(&str, Wrap); 7] = [
    ("bash -c", |inner| format!("bash -c {}", quoted(inner))),
    ("a \"$( )\" substitution", |inner| {
        format!("echo \"$({inner})\"")
    }),
    // inside backticks a backslash is doubled first, then each backtick escaped, so layers nest correctly
    ("a backtick substitution", |inner| {
        format!("echo `{}`", inner.replace('\\', "\\\\").replace('`', "\\`"))
    }),
    ("a process substitution", |inner| format!("cat <({inner})")),
    ("eval", |inner| format!("eval {}", quoted(inner))),
    ("xargs", |inner| {
        format!("echo x | xargs sh -c {}", quoted(inner))
    }),
    ("git -c alias", |inner| {
        format!("git -c alias.x={} x", quoted(&format!("!{inner}")))
    }),
];

/// `inner` behind `n` layers of `wrap`.
fn layers(wrap: Wrap, inner: &str, n: usize) -> String {
    (0..n).fold(inner.to_string(), |body, _| wrap(&body))
}

#[test]
fn a_script_nested_past_three_levels_is_denied() {
    let mut rows: Vec<(String, String, &str)> = [
        (
            r#"bash -c "bash -c \"bash -c 'bash -c \\\"echo hi\\\"'\"""#,
            "too-nested",
        ),
        // a read found at a shallower level is the denial
        (
            r#"bash -c "bash -c \"bash -c 'bash -c \\\"echo hi\\\"'\""; cat .env"#,
            "read .env",
        ),
        // an empty body past the limit holds nothing to read
        (
            r#"bash -c "bash -c \"bash -c 'bash -c \\\"\\\"'\"""#,
            "allow",
        ),
        (r#"bash -c "bash -c \"bash -c \\\"eval\\\"\"""#, "allow"),
        (
            "eval \"eval \\\"eval \\\\\\\"eval 'echo hi'\\\\\\\"\\\"\"",
            "too-nested",
        ),
    ]
    .into_iter()
    .map(|(command, want)| (command.to_string(), command.to_string(), want))
    .collect();
    let (eval, git, bash_c) = (WRAPPERS[4].1, WRAPPERS[6].1, WRAPPERS[0].1);
    rows.extend([
        // the two "scan-depth boundary: 4" calls (D-44), which upstream denies as `nesting-too-deep` since #6136:
        // a Git config script past the limit
        (
            "git config behind shells: 4".into(),
            layers(eval, "git -c alias.x='!cat .env' x", 3),
            "too-nested",
        ),
        (
            "git config script: 4".into(),
            layers(git, &layers(eval, "cat .env", 3), 1),
            "too-nested",
        ),
        // a debugger spawn past the limit is not seen, so it is too nested
        (
            "debugger x3".into(),
            layers(bash_c, "claude --agent gsd-debugger -p x", 3),
            "spawn",
        ),
        (
            "debugger x4".into(),
            layers(bash_c, "claude --agent gsd-debugger -p x", 4),
            "too-nested",
        ),
    ]);
    for (label, wrap) in WRAPPERS {
        for n in [1, 2, 3] {
            rows.push((
                format!("{label} x{n}"),
                layers(wrap, "cat .env", n),
                "read .env",
            ));
            rows.push((
                format!("{label} x{n} benign"),
                layers(wrap, "echo ok", n),
                "allow",
            ));
        }
        for n in [4, 5, 6, 10] {
            rows.push((
                format!("{label} x{n}"),
                layers(wrap, "cat .env", n),
                "too-nested",
            ));
            rows.push((
                format!("{label} x{n} benign"),
                layers(wrap, "echo ok", n),
                "too-nested",
            ));
        }
        // a read beside a body nested too deep is still the denial
        let deep = layers(wrap, "echo ok", 5);
        rows.push((
            format!("{label}: a read beside x5"),
            format!("cat .env; {deep}"),
            "read .env",
        ));
    }
    let misses: Vec<String> = rows
        .iter()
        .filter_map(|(label, command, want)| {
            let got = said(command);
            let got: String = got.chars().take(80).collect();
            (got != *want).then(|| format!("{label}: {got}, want {want}"))
        })
        .collect();
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    // the spawn scan runs outside the secret scan and holds what it cannot read on its own
    let deep = layers(bash_c, "claude --agent gsd-debugger -p x", 4);
    let (spawn, why) = rereaders::held(|| debugger::find_debugger_spawn(&deep, 0));
    assert_eq!((spawn, why), (None, Some(rereaders::Unread::Scripts)));
}
