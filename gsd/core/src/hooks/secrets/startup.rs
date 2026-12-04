//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`resolveCommand`'s `ASSIGNMENT_PREFIX_RE`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The variables whose value a shell or git reads as a file, or runs as a command, so that setting one to a secret
//! file reads it: `BASH_ENV=.env bash -xc :` sources `.env` and traces each line of it, `GIT_PAGER='cat .env' git -p
//! log` runs `cat .env`. Upstream steps over every assignment unread. The lists are from the bash 5.3, dash, zsh 5.9
//! and ksh93 manuals, git(1), git-config(1), man(1), less(1), ssh(1) and sudo(8); each name read `.env` under bash,
//! zsh, dash and ksh93 in a scratch directory or repository (`ENV` with an interactive `sh`, `dash`, `ksh` and `bash
//! --posix`; `HISTFILE` through `history -r`, `INPUTRC` through `bind -v`, the prompts in `bash -i`, a pager under
//! `script`), but `MANPAGER`, the askpass programs and `GIT_PROXY_COMMAND`, which need a terminal, a prompt or a
//! server. zsh's `ZDOTDIR` names a directory whose startup files (`.zshenv`, `.zshrc`, …) no secret is named as.

use super::command::assignment;
use super::git_config;
use super::rereaders::Judge;
use super::shell::Token;
use super::written;

/// The variables whose value names a file the shell, readline or git reads: bash's startup file for a shell that is
/// not interactive, the POSIX shells' for one that is, the history and readline files, bash's host list, and git's
/// configuration files.
const FILE_VARIABLES: [&str; 8] = [
    "BASH_ENV",
    "ENV",
    "HISTFILE",
    "INPUTRC",
    "HOSTFILE",
    "GIT_CONFIG",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
];
/// bash's variables whose value it runs, or expands with its command substitutions: before each prompt, as each
/// prompt, and before each traced command.
const SCRIPT_VARIABLES: [&str; 6] = ["PROMPT_COMMAND", "PS0", "PS1", "PS2", "PS3", "PS4"];
/// The variables whose value another program runs as a shell command: git's, man's and less's pagers, the editors
/// git and others start, git's ssh, diff, askpass and proxy commands, ssh's and sudo's askpass, and less's input
/// preprocessor and its cleanup (whose leading `|` or `-` only says how less reads its output).
const COMMAND_VARIABLES: [&str; 16] = [
    "PAGER",
    "MANPAGER",
    "GIT_PAGER",
    "EDITOR",
    "VISUAL",
    "GIT_EDITOR",
    "GIT_SEQUENCE_EDITOR",
    "GIT_SSH_COMMAND",
    "GIT_SSH",
    "GIT_EXTERNAL_DIFF",
    "GIT_ASKPASS",
    "GIT_PROXY_COMMAND",
    "SSH_ASKPASS",
    "SUDO_ASKPASS",
    "LESSOPEN",
    "LESSCLOSE",
];

/// The secret file a word reads by setting one of those variables, wherever it stands (before a command, as env's
/// operand, after `export` or `declare -x`, alone): the word itself for a file, the read in the script a prompt or an
/// exported function (`BASH_FUNC_name%%=() { … }`, which bash imports from its environment) runs.
pub(super) fn assigned_read(word: &Token, depth: usize, judge: Judge) -> Option<String> {
    let text = word.text.as_str();
    if let Some(body) = text
        .strip_prefix("BASH_FUNC_")
        .and_then(|rest| rest.split_once("%%=").map(|(_, body)| body))
    {
        return (judge.script)(
            body.trim_start().strip_prefix("()").unwrap_or(body),
            depth + 1,
        );
    }
    let (name, value) = assignment(text)?;
    if FILE_VARIABLES.contains(&name) {
        let sourced = || {
            matches!(name, "BASH_ENV" | "ENV")
                .then(|| {
                    written::texts(value)
                        .iter()
                        .find_map(|t| (judge.script)(t, depth + 1))
                })
                .flatten()
        };
        return (judge.file)(value)
            .map(|_| text.to_string())
            .or_else(sourced);
    }
    if SCRIPT_VARIABLES.contains(&name) {
        return (judge.script)(value, depth + 1);
    }
    if COMMAND_VARIABLES.contains(&name) {
        let command = value.trim_start_matches(['|', '-']);
        return (judge.script)(command, depth + 1);
    }
    git_config::variable_read(name, value, depth, judge)
}
