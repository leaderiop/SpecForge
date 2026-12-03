//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`findDebuggerCliSpawn`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The `--agent gsd-debugger` of a `claude` CLI spawn: a debugger started in a shell runs detached and returns nothing.
//! What a command runs again comes from `rereaders`, as for the secret scan, so a debugger an `eval`, a shell's
//! `-c`, `watch`, xargs's sub-command or a find action starts is a spawn (`[debugger-reads-rereaders]`).
//!
//! gsd-core v1.24.0 #6439 (`expandOperandWord`, `debuggerAgentInOperands`): bash expands `{a,b}` and `{a..z}` before
//! `claude` reads its argv, so every operand is expanded into the words bash would produce before the `--agent` scan:
//! `claude --agent {gsd-debugger,x}` and `claude {--agent,gsd-debugger}` start the debugger. A quoted word is expanded
//! too, as upstream does: the tokenizer drops the quote marks, and no real agent name holds a brace. A list past the
//! expander's 64 alternatives cannot be ruled out: upstream counts it as a launch, here it is held as too complex
//! (`[expansion-too-complex]`).

use std::collections::BTreeMap;

use super::ansi_c;
use super::heredoc;
use super::names::{MAX_GLOB_ALTERNATIVES, expand_braces};
use super::rereaders::{Rerun, Unread, hold, reruns, too_deep};
use super::scan::{Command, resolve};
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

/// `text` as bash expands its braces: `{a,b}` lists, and a letter range `{a..z}` (any step taken as 1, a superset);
/// `None` past 64 words.
fn expand_operand_word(text: &str) -> Option<Vec<String>> {
    let Some((start, end, from, to)) = letter_range(text) else {
        return expand_braces(text);
    };
    let mut out = Vec::new();
    for c in from.min(to)..=from.max(to) {
        out.extend(expand_operand_word(&format!(
            "{}{c}{}",
            &text[..start],
            &text[end..]
        ))?);
        if out.len() > MAX_GLOB_ALTERNATIVES {
            return None;
        }
    }
    Some(out)
}

/// The first `{X..Y}` or `{X..Y..N}` of `text` with letter ends: its byte span and its ends.
fn letter_range(text: &str) -> Option<(usize, usize, char, char)> {
    let b = text.as_bytes();
    (0..b.len()).find_map(|i| {
        let at = |k: usize| b.get(i + k).copied();
        let letter = |k: usize| at(k).filter(u8::is_ascii_alphabetic);
        let (from, to) = (letter(1)?, letter(4)?);
        (at(0)? == b'{' && at(2)? == b'.' && at(3)? == b'.').then_some(())?;
        let mut k = 5;
        if at(k) == Some(b'.') && at(k + 1) == Some(b'.') {
            k += 2 + usize::from(at(k + 2) == Some(b'-'));
            let digits = b[(i + k).min(b.len())..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .count();
            if digits == 0 {
                return None;
            }
            k += digits;
        }
        (at(k)? == b'}').then_some((i, i + k + 1, char::from(from), char::from(to)))
    })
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
