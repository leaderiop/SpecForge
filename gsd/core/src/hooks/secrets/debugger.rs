//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`findDebuggerCliSpawn`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The `--agent gsd-debugger` of a `claude` CLI spawn: a debugger started in a shell runs detached and returns nothing.
//! What a command runs again comes from `rereaders`, as for the secret scan, so a debugger an `eval`, a shell's
//! `-c`, `watch`, xargs's sub-command or a find action starts is a spawn (`[debugger-reads-rereaders]`), and so is one a
//! shell or `source` reads from its input (a heredoc, a here-string, a pipe, a process substitution: `feeds`) or one
//! a `${…}` default of the command word or of a claude operand names (`params`), as the secret scan reads them. The
//! readers of a command variable (`startup`), a git command setting (`git_config`) and an interpreter's program
//! (`inline::named_spawn`) are the secret scan's, given this check as their judge (`SPAWN`).
//!
//! gsd-core v1.24.0 #6439 (`expandOperandWord`, in `names`, and `debuggerAgentInOperands`): bash expands `{a,b}` and `{a..z}` before
//! `claude` reads its argv, so every operand is expanded into the words bash would produce before the `--agent` scan:
//! `claude --agent {gsd-debugger,x}` and `claude {--agent,gsd-debugger}` start the debugger. A quoted word is expanded
//! too, as upstream does: the tokenizer drops the quote marks, and no real agent name holds a brace. A list past the
//! expander's 64 alternatives, or 256 letter ranges, cannot be ruled out: upstream counts it as a launch, here it is
//! held as too complex (`[expansion-too-complex]`).

use std::cell::RefCell;

use super::ansi_c;
use super::command::{Command, resolve};
use super::feeds::{
    Input, command_words_into, fed_strings, input_texts, shell_input_texts, sourced_texts,
};
use super::git::scan_git_config;
use super::heredoc;
use super::inline;
use super::names::expand_operand_word;
use super::params;
use super::rereaders::{Judge, Rerun, Unread, hold, reruns, too_deep};
use super::scan::Segments;
use super::shell::{Kind, Reading, Token, reading, tokenize, with_reading};
use super::startup;
use super::written;

/// The spawn check as a reader's judge (`startup`, `git_config`): the launch in a script; a file starts none.
pub(super) const SPAWN: Judge = Judge {
    script: find_debugger_spawn,
    file: no_file,
};

fn no_file(_: &str) -> Option<String> {
    None
}

/// What segment `s` of a line feeds its command: its input, and the line's segments, for the text piped into it.
#[derive(Clone, Copy)]
struct Fed<'a> {
    input: Input<'a>,
    s: usize,
    segs: &'a Segments<'a>,
}

pub(super) fn is_debugger(value: &str) -> bool {
    value.rsplit(':').next() == Some("gsd-debugger")
}

/// The agent name of the first `claude --agent gsd-debugger` in `command`, scanned like `find_secret_read`: under each
/// reading of its dollar-quoting, so `claude --agent $'gsd-debugger'` is a spawn (gsd-core v1.24.0 #5441).
pub(super) fn find_debugger_spawn(command: &str, depth: usize) -> Option<String> {
    if too_deep(command, depth) {
        return None;
    }
    ansi_c::each_shell(command, || {
        if depth == 0 {
            written::reset();
        }
        spawn_in(command, depth)
    })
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
    let (segs, last) = Segments::of(&tokens);
    let mut words = Vec::new();
    for s in 0..=last {
        let seg_tokens = segs.tokens_of(s);
        let fed = fed_strings(seg_tokens);
        let at = Fed {
            input: Input {
                heredocs: segs.heredocs_of(s),
                here_strings: &fed,
            },
            s,
            segs: &segs,
        };
        command_words_into(seg_tokens, &mut words);
        // a variable a shell, git or another program runs, wherever it is set, as the secret scan reads it
        if let Some(hit) = words
            .iter()
            .find_map(|w| startup::assigned_read(w, depth, SPAWN))
        {
            return Some(hit);
        }
        let mut split = Vec::new();
        let Some(cmd) = resolve(&words, &mut split) else {
            written::record(seg_tokens, &words, None, s, &segs);
            continue;
        };
        if let Some(hit) = spawn_of(&cmd, at, depth, 0).or_else(|| word_defaults(&cmd, at, depth)) {
            return Some(hit);
        }
        written::record(seg_tokens, &words, Some(&cmd), s, &segs);
    }
    None
}

/// The debugger the first spawn in any of `texts` starts.
fn in_texts(texts: &[String], depth: usize) -> Option<String> {
    texts.iter().find_map(|t| find_debugger_spawn(t, depth + 1))
}

/// The debugger `cmd` starts when its command word's `${…}` defaults expand (`${x:-claude} --agent gsd-debugger`), as
/// the secret scan's `judge_word_defaults` reads them.
fn word_defaults(cmd: &Command, at: Fed, depth: usize) -> Option<String> {
    let hit = RefCell::new(None);
    params::matching(&cmd.word.text, |variant| {
        let (tokens, _) = tokenize(variant);
        let mut words: Vec<&Token> = tokens.iter().filter(|t| t.kind == Kind::Word).collect();
        words.extend(cmd.operands.iter().copied());
        let found = resolve(&words, &mut Vec::new()).and_then(|c| spawn_of(&c, at, depth, 0));
        let found_one = found.is_some();
        *hit.borrow_mut() = found;
        found_one
    });
    hit.into_inner()
}

/// Each variant of `text`'s `${…}` defaults, the fields of each (`params::matching` walks them all).
fn defaults_of(text: &str) -> Vec<String> {
    let all = RefCell::new(Vec::new());
    params::matching(text, |v| {
        all.borrow_mut().push(v.to_string());
        false
    });
    all.into_inner()
}

/// The agent name of the debugger `cmd` starts, itself or through what it runs again; `launches` counts the commands
/// that started it.
fn spawn_of(cmd: &Command, at: Fed, depth: usize, launches: usize) -> Option<String> {
    for run in reruns(cmd, launches) {
        let hit = match run {
            Rerun::Script(script) => find_debugger_spawn(&script, depth + 1),
            Rerun::Program(text) => inline::named_spawn(&text),
            Rerun::Command(words) => resolve(&words, &mut Vec::new())
                .and_then(|started| spawn_of(&started, at, depth, launches + 1)),
            Rerun::ShellInput(ops) => {
                in_texts(&shell_input_texts(&ops, at.input, at.s, at.segs), depth)
            }
        };
        if hit.is_some() {
            return hit;
        }
    }
    // git's command settings, and an interpreter's inline or piped program, as the secret scan reads them
    if matches!(cmd.base.as_bytes(), b"git" | b"git.exe")
        && let Some(hit) = scan_git_config(&cmd.operands, &cmd.assigns, depth, SPAWN)
    {
        return Some(hit);
    }
    if inline::is_interpreter(&cmd.base)
        && let Some(hit) = cmd
            .operands
            .iter()
            .map(|o| o.text.to_string())
            .chain(input_texts(at.input, at.s, at.segs))
            .find_map(|text| inline::named_spawn(&text))
    {
        return Some(hit);
    }
    if cmd.base == "source" || cmd.base == "." {
        return cmd
            .operands
            .iter()
            .find_map(|w| in_texts(&sourced_texts(w, at.input, at.s, at.segs), depth));
    }
    if cmd.base != "claude" && cmd.base != "claude.exe" {
        return None;
    }
    // each operand's readings: its brace expansion, and that of each of its `${…}` defaults (`--agent ${x:-gsd-debugger}`)
    let mut expanded = Vec::with_capacity(cmd.operands.len());
    for o in &cmd.operands {
        let mut readings = Vec::new();
        for text in std::iter::once(o.text.to_string()).chain(defaults_of(&o.text)) {
            let Some(words) = expand_operand_word(&text) else {
                hold(Unread::Braces);
                return None;
            };
            readings.push(words);
        }
        expanded.push(readings);
    }
    debugger_agent_in(&expanded)
}

/// The `--agent` value of a debugger launch among the operands, each read every way (`expanded[i]`): the next word of
/// the same reading when there is one (`{--agent,x}`), else any word of any reading of the next operand (a superset:
/// `--agent {x,gsd-debugger}` hands claude only `x` as the value).
fn debugger_agent_in(expanded: &[Vec<Vec<String>>]) -> Option<String> {
    for (i, readings) in expanded.iter().enumerate() {
        for words in readings {
            for (j, text) in words.iter().enumerate() {
                if text == "--agent" {
                    let next = words.get(j + 1).map(std::slice::from_ref);
                    let hit = match next {
                        Some(next) => next.iter().find(|c| is_debugger(c)),
                        None => expanded
                            .get(i + 1)
                            .into_iter()
                            .flatten()
                            .flatten()
                            .find(|c| is_debugger(c)),
                    };
                    if let Some(hit) = hit {
                        return Some(hit.clone());
                    }
                } else if let Some(v) = text.strip_prefix("--agent=").filter(|v| is_debugger(v)) {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}
