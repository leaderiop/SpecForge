//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #5514 ("the command inside an env -S string"): `env -S STRING` splits STRING into words by env's
//! own rules, in each of its seven readings, and the words stand where the option stood: they are the command env
//! runs, never a shell script. A string split out of a string nested past three is too nested. A reserved word in
//! front of `env` hides nothing here, where upstream lets it through (`[env-split-string-reserved-word]`).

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
    } else if reason.contains("nests env -S strings past 3 levels") {
        "too-nested".into()
    } else {
        reason
    }
}

/// The rows whose answer is not `want`, each with what the guard said.
fn misses(rows: &[(String, &str)]) -> Vec<String> {
    rows.iter()
        .filter_map(|(command, want)| {
            let got = said(command);
            (got != *want).then(|| format!("{command:?}: {got}, want {want}"))
        })
        .collect()
}

/// `inner` behind `depth` levels of `env -S`, quoted as a shell user writes it: single quotes outermost, and env's
/// double quotes inside (upstream's `nested`).
fn nested(inner: &str, depth: usize) -> String {
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let s = (1..depth).fold(inner.to_string(), |s, _| format!("env -S {}", quote(&s)));
    format!("env -S '{s}'")
}

#[test]
fn env_split_string_words_are_the_command() {
    let mut rows: Vec<(String, &str)> = [
        // every spelling of the option
        ("env -S 'cat .env'", "read .env"),
        ("env -S'cat .env'", "read .env"),
        ("env --split-string='cat .env'", "read .env"),
        ("env --split-string 'cat .env'", "read .env"),
        ("env --s 'cat .env'", "read .env"),
        ("env --split 'cat .env'", "read .env"),
        ("env --split-s='cat .env'", "read .env"),
        ("env -iS 'cat' .env", "read .env"),
        // the words stand where the option stood, so the file can follow the string
        ("env -S 'cat' .env", "read .env"),
        ("env -S 'sudo -u root cat' .env", "read .env"),
        ("env -S 'sh -c \"cat .env\"'", "read .env"),
        ("env -S \"bash -c 'cat .env'\"", "read .env"),
        ("sudo env -S 'cat .env'", "read .env"),
        // env's own escapes and split rules
        (r"env -S 'bash -c cat\t.env'", "read .env"),
        (r#"env -S 'bash\_-c\_"cat .env"'"#, "read .env"),
        (r"env -S 'cat .env\c ignored'", "read .env"),
        (r#"env -S 'bash -c "true;\_cat .env"'"#, "read .env"),
        ("env -S 'cat ${HOME} .env'", "read .env"),
        ("env -S 'cat a#b .env'", "read .env"),
        ("env -S 'bash -c #' 'cat .env'", "read .env"),
        ("env -S 'bash -c  \"cat .env\"'", "read .env"),
        ("env -S 'time -f \"\" cat .env'", "read .env"),
        ("env -S 'cat\n.env'", "read .env"),
        // the reading that skips the string as the option's value is kept
        ("env -S 'echo' cat .env", "read .env"),
        ("X=-- env -S '${X}' bash -c 'cat .env'", "read .env"),
        // a template, a name check, a benign string, and a `;` that is a word, not a second command
        ("env -S 'cat .env.example'", "allow"),
        ("env -S 'ls -la .env'", "allow"),
        ("env -S 'echo hi' there", "allow"),
        ("env -S 'echo ; cat .env'", "allow"),
        // the spawn scan reads the split words too
        ("env -S 'claude --agent gsd-debugger' -p x", "spawn"),
        ("env -S 'echo' claude --agent gsd-debugger -p hi", "spawn"),
    ]
    .into_iter()
    .map(|(command, want)| (command.to_string(), want))
    .collect();
    // under bsd's escapes a backslash before a blank is that blank; under uutils a backslash-newline is removed
    rows.push(("env -S 'env -S cat\\n.env'".into(), "read .env"));
    for depth in [1, 2, 3] {
        rows.push((nested("cat .env", depth), "read .env"));
        rows.push((nested("echo hi", depth), "allow"));
    }
    for depth in [4, 5] {
        rows.push((nested("cat .env", depth), "too-nested"));
        rows.push((nested("echo hi", depth), "too-nested"));
    }
    let misses = misses(&rows);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn a_reserved_word_before_env_split_string_hides_nothing() {
    let rows: Vec<(String, &str)> = [
        ("if true; then env -S 'cat .env'; fi", "read .env"),
        ("! env -S 'cat .env'", "read .env"),
        ("while true; do env -S 'cat .env'; done", "read .env"),
        ("for i in 1; do env -S 'cat .env'; done", "read .env"),
        ("if false; then :; else env -S 'cat .env'; fi", "read .env"),
        (
            "if false; then :; elif env -S 'cat .env'; then :; fi",
            "read .env",
        ),
        ("until env -S 'cat .env'; do :; done", "read .env"),
        ("coproc env -S 'cat .env'", "read .env"),
        ("! ! env -S 'cat .env'", "read .env"),
        ("if true; then sh -c 'cat .env'; fi", "read .env"),
        (
            "if true; then env -S 'claude --agent gsd-debugger -p x'; fi",
            "spawn",
        ),
        // zsh's precommand modifiers stand before a command too
        ("noglob env -S 'cat .env'", "read .env"),
        ("nocorrect env -S 'cat .env'", "read .env"),
        ("- env -S 'cat .env'", "read .env"),
        ("repeat 1 env -S 'cat .env'", "read .env"),
        ("noglob nocorrect sh -c 'cat .env'", "read .env"),
        ("noglob env -S 'claude --agent gsd-debugger -p x'", "spawn"),
        ("if true; then env -S 'echo hi'; fi", "allow"),
        ("! test -f .env", "allow"),
        ("noglob env -S 'echo hi'", "allow"),
        ("repeat 3 echo .env", "allow"),
    ]
    .into_iter()
    .map(|(command, want)| (command.to_string(), want))
    .collect();
    let misses = misses(&rows);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// `property: env -S words read as if written out, or as the string skipped`: under each `env -S` reading the secret
/// scan and then the spawn check run, so a launch the unsplit reading sees is the denial before a read only a
/// splitting reading finds, as upstream ranks them.
#[test]
fn a_launch_the_unsplit_reading_sees_outranks_a_split_read() {
    let tab = |a: &str, b: &str| format!("{a}\t{b}");
    let rows: Vec<(String, &str)> = vec![
        (
            tab(
                r#"env -S ''\''timeout'\'' "5" "bash"\_"-c""#,
                r#""cat \\.env"' claude --agent gsd-debugger -p hi"#,
            ),
            "spawn",
        ),
        (
            tab(
                r#"env -S ''\''timeout'\'' "5" #c d
"bash"\_"-c""#,
                r#""cat \\.env"' claude --agent gsd-debugger -p hi"#,
            ),
            "spawn",
        ),
        (
            "env -S 'cat .env' claude --agent gsd-debugger".into(),
            "spawn",
        ),
        ("env -S 'cat .env' echo hi".into(), "read .env"),
    ];
    let misses = misses(&rows);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// `assignments and option-like words around a split string`: zsh's `-` modifier stands only where the shell reads a
/// command; a `-` env reads among its options, or runs after `--`, is not the shell's, and the words after it are read
/// as upstream reads them.
#[test]
fn a_dash_env_reads_is_not_zshs_modifier() {
    let rows: Vec<(String, &str)> = [
        ("env -S 'PATH=.' - .env", "read .env"),
        ("env -- - -S .env", "read .env"),
        ("env - cat .env", "read .env"),
        ("sudo - cat .env", "read .env"),
        ("- cat .env", "read .env"),
        ("- echo .env", "allow"),
        // POSIX's `-`, env's `-i`, among its options: macOS env runs the command after it (each printed the file in
        // a scratch directory), and GNU env reads a `-` after `--` so too
        ("env - bash -c 'cat .env'", "read .env"),
        ("env - sh -c 'cat .env'", "read .env"),
        ("env -i - sh -c 'cat .env'", "read .env"),
        ("env - - sh -c 'cat .env'", "read .env"),
        ("env -u X - sh -c 'cat .env'", "read .env"),
        ("env -- - sh -c 'cat .env'", "read .env"),
        ("env - echo .env", "allow"),
        ("env - claude --agent gsd-debugger -p x", "spawn"),
    ]
    .into_iter()
    .map(|(command, want)| (command.to_string(), want))
    .collect();
    let misses = misses(&rows);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}
