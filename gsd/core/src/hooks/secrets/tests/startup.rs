//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A variable a shell or git reads as a file, or runs, set to read a secret (`startup`), and the assignment forms
//! (`X+=1`, `a[0]=1`) that stand before a command as a plain one does.

use super::v1_24::bash;
use super::*;

/// What the guard says of `command`: `read <what the reason names>`, `allow`, or the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        return "allow".into();
    }
    reason
        .split_once("would read '")
        .and_then(|(_, rest)| rest.split_once("', which matches"))
        .map_or(reason.clone(), |(read, _)| format!("read {read}"))
}

/// Each read row printed a fake `.env` under bash 5.3, zsh 5.9, dash and ksh93 in a scratch directory (`X+=1` and
/// `a[0]=1` under the shells that take them as assignments: bash and ksh93, and zsh for `+=`).
#[test]
fn a_variable_a_shell_reads_as_a_file_or_runs_reads_the_secret_it_names() {
    let rows = [
        ("BASH_ENV=.env bash -xc :", "read BASH_ENV=.env"),
        ("env BASH_ENV=.env bash -xc :", "read BASH_ENV=.env"),
        ("BASH_ENV+=.env bash -xc :", "read BASH_ENV+=.env"),
        ("env -S 'BASH_ENV=.env bash -xc :'", "read BASH_ENV=.env"),
        ("export BASH_ENV=.env; bash -c :", "read BASH_ENV=.env"),
        (
            "BASH_ENV=.env; export BASH_ENV; bash -c :",
            "read BASH_ENV=.env",
        ),
        ("declare -x BASH_ENV=.env; bash -c :", "read BASH_ENV=.env"),
        ("ENV=.env sh -ixc :", "read ENV=.env"),
        ("ENV=.env dash -ic :", "read ENV=.env"),
        ("ENV=.env bash --posix -ic :", "read ENV=.env"),
        (
            "HISTFILE=.env bash -ic 'history -r; history'",
            "read HISTFILE=.env",
        ),
        ("INPUTRC=.env bash -ic 'bind -v'", "read INPUTRC=.env"),
        (
            "HOSTFILE=.env bash -ic 'compgen -A hostname'",
            "read HOSTFILE=.env",
        ),
        (
            "GIT_CONFIG_GLOBAL=.env git config --global --list",
            "read GIT_CONFIG_GLOBAL=.env",
        ),
        ("GIT_CONFIG=.env git config --list", "read GIT_CONFIG=.env"),
        (
            "GIT_CONFIG_SYSTEM=.env git config --system --list",
            "read GIT_CONFIG_SYSTEM=.env",
        ),
        ("PROMPT_COMMAND='cat .env' bash -i", "read .env"),
        ("PS1='$(cat .env)' bash -i", "read .env"),
        ("PS4='$(cat .env)' bash -xc :", "read .env"),
        (
            "env 'BASH_FUNC_x%%=() { cat .env; }' bash -c x",
            "read .env",
        ),
        // an append or an element assignment stands before the command as a plain one does
        ("X+=1 bash -c 'cat .env'", "read .env"),
        ("a[0]=1 bash -c 'cat .env'", "read .env"),
        ("a[0]+=1 cat .env", "read .env"),
        // a template, another variable, a harmless prompt
        ("ENV=.env.example sh -i", "allow"),
        ("BASH_ENV=notes.sh bash -c :", "allow"),
        ("FOO=.env bash -c :", "allow"),
        ("PS4='+ ' bash -xc :", "allow"),
        ("PROMPT_COMMAND='echo hi' bash -i", "allow"),
    ];
    let differ: Vec<String> = rows
        .iter()
        .filter_map(|&(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command:?}: {got}, want {want}"))
        })
        .collect();
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
