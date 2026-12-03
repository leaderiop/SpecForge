//! Ported from gsd-core v1.19.0 hooks/gsd-secret-read-guard.js (`findDebuggerCliSpawn`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The `--agent gsd-debugger` of a `claude` CLI spawn: a debugger started in a shell runs detached and returns nothing.
//! What a command runs again comes from `rereaders`, as for the secret scan, so a debugger an `eval`, a shell's
//! `-c`, `watch`, xargs's sub-command or a find action starts is a spawn (`[debugger-reads-rereaders]`).

use std::collections::BTreeMap;

use super::ansi_c;
use super::rereaders::{Rerun, reruns, too_deep};
use super::scan::{Command, resolve};
use super::shell::{Kind, Token, tokenize};

fn is_debugger(value: &str) -> bool {
    value.rsplit(':').next() == Some("gsd-debugger")
}

/// The agent name of the first `claude --agent gsd-debugger` in `command`, scanned like `find_secret_read`: under each
/// reading of its dollar-quoting, so `claude --agent $'gsd-debugger'` is a spawn (gsd-core v1.24.0 #5441).
pub(super) fn find_debugger_spawn(command: &str, depth: usize) -> Option<String> {
    if too_deep(command, depth) {
        return None;
    }
    ansi_c::each_shell(command, || spawn_in(command, depth))
}

/// One reading of `find_debugger_spawn`.
fn spawn_in(command: &str, depth: usize) -> Option<String> {
    let (tokens, nested) = tokenize(command);
    for sub in &nested {
        if let Some(hit) = find_debugger_spawn(sub, depth + 1) {
            return Some(hit);
        }
    }
    let mut by_seg: BTreeMap<usize, Vec<&Token>> = BTreeMap::new();
    for t in tokens
        .iter()
        .filter(|t| matches!(t.kind, Kind::Word | Kind::Op))
    {
        by_seg.entry(t.seg).or_default().push(t);
    }
    for seg_tokens in by_seg.values() {
        let mut words = Vec::new();
        let mut k = 0;
        while k < seg_tokens.len() {
            let t = seg_tokens[k];
            k += 1;
            if t.kind == Kind::Op {
                if !t.dup && seg_tokens.get(k).is_some_and(|n| n.kind == Kind::Word) {
                    k += 1;
                }
            } else {
                words.push(t);
            }
        }
        let mut split = Vec::new();
        let Some(cmd) = resolve(&words, &mut split) else {
            continue;
        };
        if let Some(hit) = spawn_of(&cmd, depth, 0) {
            return Some(hit);
        }
    }
    None
}

/// The agent name of the debugger `cmd` starts, itself or through what it runs again; `launches` counts the commands
/// that started it.
fn spawn_of(cmd: &Command, depth: usize, launches: usize) -> Option<String> {
    for run in reruns(cmd, launches) {
        let hit = match run {
            Rerun::Script(script) => find_debugger_spawn(&script, depth + 1),
            Rerun::Command(words) => resolve(&words, &mut Vec::new())
                .and_then(|started| spawn_of(&started, depth, launches + 1)),
            // a shell's script file or input is the secret scan's
            Rerun::ShellInput(_) => None,
        };
        if hit.is_some() {
            return hit;
        }
    }
    if cmd.base != "claude" && cmd.base != "claude.exe" {
        return None;
    }
    let operands = &cmd.operands;
    for (k, o) in operands.iter().enumerate() {
        if o.text == "--agent" {
            if let Some(v) = operands.get(k + 1).filter(|v| is_debugger(&v.text)) {
                return Some(v.text.clone());
            }
        } else if let Some(v) = o.text.strip_prefix("--agent=").filter(|v| is_debugger(v)) {
            return Some(v.to_string());
        }
    }
    None
}
