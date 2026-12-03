//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`findDebuggerCliSpawn`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The `--agent gsd-debugger` of a `claude` CLI spawn: a debugger started in a shell runs detached and returns nothing.
//! What a command runs again comes from `rereaders`, as for the secret scan, so a debugger an `eval`, a shell's
//! `-c`, `watch`, xargs's sub-command or a find action starts is a spawn (`[debugger-reads-rereaders]`).
//!
//! gsd-core v1.24.0 #6439 (`expandOperandWord`, in `names`, and `debuggerAgentInOperands`): bash expands `{a,b}` and `{a..z}` before
//! `claude` reads its argv, so every operand is expanded into the words bash would produce before the `--agent` scan:
//! `claude --agent {gsd-debugger,x}` and `claude {--agent,gsd-debugger}` start the debugger. A quoted word is expanded
//! too, as upstream does: the tokenizer drops the quote marks, and no real agent name holds a brace. A list past the
//! expander's 64 alternatives, or 256 letter ranges, cannot be ruled out: upstream counts it as a launch, here it is
//! held as too complex (`[expansion-too-complex]`).

use std::collections::BTreeMap;

use super::ansi_c;
use super::command::{Command, resolve};
use super::heredoc;
use super::names::expand_operand_word;
use super::rereaders::{Rerun, Unread, hold, reruns, too_deep};
use super::shell::{Kind, Reading, Token, reading, tokenize, with_reading};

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

/// The debugger-spawn scan of a whole command (upstream's `findDebuggerCliSpawnEitherWay`): it reads spans as before
/// #5515, with no heredoc queue, because a queued orphan takes lines a real shell runs (`echo $(cat <<EOF) x` then
/// `claude --agent gsd-debugger` spawns it), and, when a brace or a `${` was read as a heredoc tag's text, the earlier
/// brace reading too (`: <<} E` then `E` then the spawn).
pub(super) fn find_debugger_spawn_either_way(command: &str) -> Option<String> {
    let before = heredoc::set_brace_tag(false);
    let plain = Reading {
        orphan_bodies: false,
        ..reading()
    };
    let spawn = with_reading(plain, || find_debugger_spawn(command, 0)).or_else(|| {
        let braces = Reading {
            brace_tags: false,
            ..plain
        };
        heredoc::brace_tag_read()
            .then(|| with_reading(braces, || find_debugger_spawn(command, 0)))
            .flatten()
    });
    heredoc::set_brace_tag(before);
    spawn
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
    let mut expanded = Vec::with_capacity(cmd.operands.len());
    for o in &cmd.operands {
        let Some(words) = expand_operand_word(&o.text) else {
            hold(Unread::Braces);
            return None;
        };
        expanded.push(words);
    }
    debugger_agent_in(&expanded)
}

/// The `--agent` value of a debugger launch among the expanded operands: the next word of the same operand's
/// expansion when there is one (`{--agent,x}`), else any word of the next operand's (a superset: `--agent
/// {x,gsd-debugger}` hands claude only `x` as the value).
fn debugger_agent_in(expanded: &[Vec<String>]) -> Option<String> {
    for (i, words) in expanded.iter().enumerate() {
        for (j, text) in words.iter().enumerate() {
            if text == "--agent" {
                let candidates = match words.get(j + 1) {
                    Some(next) => std::slice::from_ref(next),
                    None => expanded.get(i + 1).map_or(&[][..], Vec::as_slice),
                };
                if let Some(hit) = candidates.iter().find(|c| is_debugger(c)) {
                    return Some(hit.clone());
                }
            } else if let Some(v) = text.strip_prefix("--agent=").filter(|v| is_debugger(v)) {
                return Some(v.to_string());
            }
        }
    }
    None
}
