//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A variable a shell, git or another program reads as a file, or runs, set to read a secret (`startup`), a git
//! setting that does (`git_config`), and the assignment forms (`X+=1`, `a[0]=1`) that stand before a command as a
//! plain one does.

use super::v1_24::bash;
use super::*;

/// What the guard says of `command`: `read <what the reason names>`, `program` (too complex), `allow`, or the reason
/// of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        return "allow".into();
    }
    if reason.contains("runs a program that runs a command or reads a file") {
        return "program".into();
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
    holds(&rows);
}

fn holds(rows: &[(&str, &str)]) {
    let differ: Vec<String> = rows
        .iter()
        .filter_map(|&(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command:?}: {got}, want {want}"))
        })
        .collect();
    assert!(
        differ.is_empty(),
        "{} of {}:\n{}",
        differ.len(),
        rows.len(),
        differ.join("\n")
    );
}

/// A variable or a git setting whose value git, man, less, ssh or sudo runs as a command is read as the shell reads a
/// script. Each read row printed a fake `.env` under bash 5.3, zsh 5.9, dash and ksh93 in a scratch repository (a pager
/// under `script`, which gives it a terminal; `VISUAL` with a terminal that is not `dumb`); `MANPAGER`, the askpass
/// programs and `core.gitProxy` are from man(1), less(1), ssh(1), sudo(8) and git-config(1), which a scratch
/// directory cannot reach.
#[test]
fn a_variable_or_git_setting_that_names_a_command_is_read_as_a_script() {
    holds(&[
        ("GIT_PAGER='cat .env #' git -p status", "read .env"),
        ("PAGER='cat .env #' git -p status", "read .env"),
        ("MANPAGER='cat .env #' man ls", "read .env"),
        (
            "GIT_EDITOR='cat .env >&2; :' git commit --allow-empty",
            "read .env",
        ),
        (
            "EDITOR='cat .env >&2; :' git commit --allow-empty",
            "read .env",
        ),
        (
            "env VISUAL='cat .env >&2; :' git commit --allow-empty",
            "read .env",
        ),
        (
            "GIT_SEQUENCE_EDITOR='cat .env >&2; :' git rebase -i HEAD~1",
            "read .env",
        ),
        (
            "GIT_SSH_COMMAND='cat .env >&2; false' git ls-remote ssh://h/r",
            "read .env",
        ),
        ("GIT_SSH='cat .env' git ls-remote ssh://h/r", "read .env"),
        ("GIT_EXTERNAL_DIFF='cat .env #' git diff", "read .env"),
        ("GIT_ASKPASS='cat .env #' git fetch", "read .env"),
        ("SSH_ASKPASS='cat .env #' ssh h", "read .env"),
        ("SUDO_ASKPASS='cat .env #' sudo -A true", "read .env"),
        (
            "GIT_PROXY_COMMAND='cat .env #' git fetch git://h/r",
            "read .env",
        ),
        ("LESSOPEN='|cat .env #%s' less f", "read .env"),
        ("LESSOPEN='cat .env >&2; echo f #%s' less f", "read .env"),
        ("LESSCLOSE='cat .env #%s %s' less f", "read .env"),
        ("export GIT_PAGER='cat .env #'; git -p status", "read .env"),
        ("git -c core.pager='cat .env #' -p status", "read .env"),
        ("git -c pager.status='cat .env #' status", "read .env"),
        ("git -c core.editor='cat .env >&2; :' commit", "read .env"),
        (
            "git -c sequence.editor='cat .env >&2; :' rebase -i HEAD~1",
            "read .env",
        ),
        (
            "git -c core.sshCommand='cat .env >&2; false' ls-remote ssh://h/r",
            "read .env",
        ),
        ("git -c diff.external='cat .env #' diff", "read .env"),
        (
            "git -c diff.t.textconv='cat .env >&2; cat' diff",
            "read .env",
        ),
        (
            "git -c credential.helper='!cat .env >&2; :' fetch",
            "read .env",
        ),
        (
            "git -c credential.helper='store --file .env' fetch",
            "read .env",
        ),
        (
            "git -c core.fsmonitor='cat .env >&2; false #' status",
            "read .env",
        ),
        ("git -c core.askPass='cat .env #' fetch", "read .env"),
        (
            "git -c core.gitProxy='cat .env #' fetch git://h/r",
            "read .env",
        ),
        ("git -c alias.x='!cat .env' x", "read .env"),
        ("git -c 'alias.x=diff --no-index .env f' x", "read .env"),
        ("git -c commit.template=.env commit", "read .env"),
        (
            "git -c protocol.ext.allow=always ls-remote 'ext::sh -c cat% .env% >&2'",
            "read .env",
        ),
        (
            "X='cat .env >&2; false' git --config-env=core.sshCommand=X ls-remote ssh://h/r",
            "read .env",
        ),
        (
            "X='cat .env #' git --config-env core.pager=X -p log",
            "read .env",
        ),
        (
            "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.sshCommand GIT_CONFIG_VALUE_0='cat .env >&2; false' git ls-remote ssh://h/r",
            "read .env",
        ),
        (
            r#"GIT_CONFIG_PARAMETERS="'core.sshcommand'='cat .env >&2; false'" git ls-remote ssh://h/r"#,
            "read .env",
        ),
        // a command the guard cannot see: the variable `--config-env` names is set elsewhere
        (
            "git --config-env=core.sshCommand=X ls-remote ssh://h/r",
            "program",
        ),
        // a command that reads no secret, a setting that names none, a variable no program runs
        ("GIT_PAGER=cat git -p log", "allow"),
        ("EDITOR=vim git commit", "allow"),
        ("LESSOPEN='|lesspipe.sh %s' less f", "allow"),
        ("git -c core.pager=less -c user.name=a log", "allow"),
        ("git -c credential.helper=osxkeychain fetch", "allow"),
        ("git -c core.fsmonitor=true status", "allow"),
        ("X=less git --config-env=core.pager=X log", "allow"),
        ("git --config-env=user.name=NAME log", "allow"),
        ("FOO='cat .env' git status", "allow"),
        // zsh reads `$ZDOTDIR/.zshenv`, `.zprofile`, `.zshrc`, `.zlogin` and `.zlogout`: names no secret has, so the
        // guard reads nothing more; a secret is put there only by a copy or a link, which reads or names it
        ("ZDOTDIR=z zsh -ic exit", "allow"),
        ("ZDOTDIR=.env zsh -c :", "allow"),
        ("ln -s ../.env z/.zshenv", "read ../.env"),
        ("cp .env z/.zshrc", "read .env"),
    ]);
}
