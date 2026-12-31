//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`findDebuggerCliSpawn`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The `--agent gsd-debugger` of a `claude` CLI spawn: a debugger started in a shell runs detached and returns nothing.
//! The walk that finds the secret read finds the launch (`scan::walk`), so a debugger is a spawn wherever a command
//! that reads a secret would be read: what an `eval`, a shell's `-c`, `watch`, xargs's sub-command or a find action
//! runs (`[debugger-reads-rereaders]`), a shell's or `source`'s input (`feeds`), a `${…}` default or a brace list of
//! the command word (`params`), a command variable (`startup`), a git command setting (`git_config`) and an
//! interpreter's program (`inline::named_spawn`).
//!
//! gsd-core v1.24.0 #6439 (`expandOperandWord`, in `names`, and `debuggerAgentInOperands`): bash expands `{a,b}` and `{a..z}` before
//! `claude` reads its argv, so every operand is expanded into the words bash would produce before the `--agent` scan:
//! `claude --agent {gsd-debugger,x}` and `claude {--agent,gsd-debugger}` start the debugger. A quoted word is expanded
//! too, as upstream does: the tokenizer drops the quote marks, and no real agent name holds a brace. A list past the
//! expander's 64 alternatives, or 256 letter ranges, cannot be ruled out: upstream counts it as a launch, here it is
//! held as too complex (`[expansion-too-complex]`).

use std::cell::RefCell;

use super::names::expand_operand_word;
use super::params;
use super::rereaders::{Unread, hold};
use super::shell::Token;

pub(super) fn is_debugger(value: &str) -> bool {
    value.rsplit(':').next() == Some("gsd-debugger")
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

/// The agent name of the debugger `claude` started with `operands` runs: each operand read every way, its brace
/// expansion and that of each of its `${…}` defaults (`--agent ${x:-gsd-debugger}`).
pub(super) fn launched(operands: &[&Token]) -> Option<String> {
    let mut expanded = Vec::with_capacity(operands.len());
    for o in operands {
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
