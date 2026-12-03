//! Ported from gsd-core v1.19.0 hooks/gsd-secret-read-guard.js (the tokenizer's separators), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #6438 (`braceStartsGroup`): `{` and `}` are reserved words, which open or close a group only where
//! a command may start. Anywhere else they are ordinary words (`printf '%s|' cat { x }` prints `cat|{|x|}|`; `cat {
//! .env` runs cat on `{` and `.env`), so the word after one is an operand, not a new command.

use super::shell::{Kind, Token};

/// The first command word of a segment, found once, incrementally, so a run of lone braces is read in linear time.
#[derive(Default)]
pub(super) struct Head {
    seg: Option<usize>,
    scanned: usize,
    word: Option<usize>,
    skip_target: bool,
    condition: bool,
}

/// The reserved words that may stand before a command (`then { cat .env; }`), those that make a `{` after them a
/// zsh body (`if true { … }`), and the heads that take a compound body after their own words (`function f {`).
const BEFORE_COMMAND: [&str; 8] = ["if", "then", "else", "elif", "do", "while", "until", "!"];
const CONDITION_WORDS: [&str; 4] = ["if", "elif", "while", "until"];
const COMPOUND_HEADS: [&str; 14] = [
    "function", "coproc", "time", "for", "foreach", "select", "repeat", "case", "always", "[[",
    "esac", "fi", "done", "end",
];

/// An assignment before a command: `NAME=`, `NAME[sub]=`, `NAME+=`.
fn assignment_prefix(text: &str) -> bool {
    let name = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    if name == 0 || text.as_bytes()[0].is_ascii_digit() {
        return false;
    }
    let mut rest = &text[name..];
    if rest.starts_with('[') {
        let Some(close) = rest.find(']') else {
            return false;
        };
        rest = &rest[close + 1..];
    }
    rest.strip_prefix('+').unwrap_or(rest).starts_with('=')
}

impl Head {
    /// Whether a command may start here: past the reserved words before one, a redirection with its target, the
    /// assignments, or after a head that takes a compound body. Whatever is unclear is a group: a wrong group costs a
    /// false positive, a wrong word a read the guard no longer sees.
    pub(super) fn starts_group(&mut self, tokens: &[Token], seg: usize) -> bool {
        let h = self;
        if h.seg != Some(seg) {
            let mut scanned = tokens.len();
            while scanned > 0 && tokens[scanned - 1].seg == seg {
                scanned -= 1;
            }
            // `>&out`: the `&` after a redirection ends a segment here, and the word after it is its target
            let skip_target = scanned >= 2 && {
                let (op, amp) = (&tokens[scanned - 2], &tokens[scanned - 1]);
                amp.kind == Kind::Sep && amp.text == "&" && op.kind == Kind::Op && !op.dup
            };
            *h = Head {
                seg: Some(seg),
                scanned,
                skip_target,
                ..Head::default()
            };
        }
        while h.word.is_none() && h.scanned < tokens.len() {
            let t = &tokens[h.scanned];
            h.scanned += 1;
            match t.kind {
                Kind::Op => h.skip_target = !t.dup,
                Kind::Word if h.skip_target => h.skip_target = false,
                Kind::Word if !t.quoted && BEFORE_COMMAND.contains(&t.text.as_str()) => {
                    h.condition |= CONDITION_WORDS.contains(&t.text.as_str());
                }
                Kind::Word if assignment_prefix(&t.text) => {}
                Kind::Word => h.word = Some(h.scanned - 1),
                _ => {}
            }
        }
        h.condition
            || h.word.is_none_or(|k| {
                !tokens[k].quoted && COMPOUND_HEADS.contains(&tokens[k].text.as_str())
            })
    }
}
