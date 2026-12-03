//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #5852 ("sudo/doas value options the wrapper table missed"): sudo's `-a`, `-c`, `--auth-type`
//! and `--login-class` and doas's `-a` take the next word as their value, so the command is the word after it; and
//! sudo's no-value `--login` is not a prefix of the valued `--login-class`.

use super::v1_24::bash;
use super::*;

/// What the guard says of `command`: `read .env`, `spawn`, `allow`, or the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        "allow".into()
    } else if reason.contains("would read '.env'") {
        "read .env".into()
    } else if reason.contains("'--agent gsd-debugger'") {
        "spawn".into()
    } else {
        reason
    }
}

#[test]
fn a_sudo_or_doas_option_value_does_not_hide_the_command() {
    let mut rows: Vec<(&str, &str)> = [
        // the value is the next word, so the command is the one after it
        "sudo -c ls cat .env",
        "sudo --login-class ls cat .env",
        "sudo -a echo cat .env",
        "sudo --auth-type echo cat .env",
        "sudo --auth-type x cat .env",
        "sudo -c timeout cat .env",
        "doas -a ls cat .env",
        "sudo -cls cat .env",
        "doas -als cat .env",
        "sudo -c ls bash -c 'cat .env'",
        "doas -a ls bash -c 'cat .env'",
        // still read: a value option before, and `--login` takes no value
        "sudo -u root cat .env",
        "doas -u root cat .env",
        "sudo -c staff cat .env",
        "sudo -E cat .env",
        "sudo --login cat .env",
        "sudo --login bash -c 'cat .env'",
        "sudo --login -u root cat .env",
        // the xargs pipe resolves the command before it through the same table
        "sudo -c staff echo .env | xargs cat",
        "sudo --login echo .env | xargs cat",
    ]
    .into_iter()
    .map(|c| (c, "read .env"))
    .collect();
    // the option takes exactly one word: `ls` lists the name and reads no file
    rows.extend(
        [
            "sudo -c staff ls .env",
            "doas -a passwd ls .env",
            "sudo --auth-type bsdauth ls .env",
            "sudo -n ls .env",
            "sudo -E -H ls .env",
            "sudo --login ls .env",
        ]
        .map(|c| (c, "allow")),
    );
    rows.push(("sudo -c ls claude --agent gsd-debugger -p hi", "spawn"));
    let differ: Vec<String> = rows
        .into_iter()
        .filter_map(|(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command}: {got}, want {want}"))
        })
        .collect();
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
