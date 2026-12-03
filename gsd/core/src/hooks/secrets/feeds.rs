//! Ported from gsd-core v1.19.0 hooks/gsd-secret-read-guard.js (`reconstructedScript`, `reconstructedProcsub`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! What a command hands the next one: the text it prints into a pipe or a process substitution, which a shell there
//! runs as its script.
//!
//! gsd-core v1.24.0 #6182 (`catPrintedText`, `passesStdinThrough`, `pipeSourceText`, `commandWords`,
//! `hereStringTargets`): a bare `cat` or `tee` prints the heredoc or here-string it is given, and a `tee` or a bare
//! `cat` with nothing fed to it passes the text piped into it on.

use super::scan::{Command, Segments, resolve};
use super::shell::{Kind, Token, tokenize};

/// What a segment feeds its command on stdin besides a pipe: its heredoc bodies and here-strings.
#[derive(Clone, Copy, Default)]
pub(super) struct Input<'a> {
    pub heredocs: &'a [&'a Token],
    pub here_strings: &'a [String],
}

impl Input<'_> {
    /// The text the feeds hand stdin, bodies then strings joined by a newline, or none when nothing is fed.
    fn text(self) -> Option<String> {
        let parts: Vec<&str> = self
            .heredocs
            .iter()
            .map(|h| h.text.as_str())
            .chain(self.here_strings.iter().map(String::as_str))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }
}

/// The words of a segment's command: a redirection's target (`<<< text`, `> file`) is not an operand.
pub(super) fn command_words<'a>(tokens: &[&'a Token]) -> Vec<&'a Token> {
    let mut words = Vec::new();
    let mut k = 0;
    while let Some(&t) = tokens.get(k) {
        k += 1;
        if t.kind == Kind::Op {
            k += usize::from(!t.dup && tokens.get(k).is_some_and(|n| n.kind == Kind::Word));
        } else if t.kind == Kind::Word {
            words.push(t);
        }
    }
    words
}

/// The here-string targets of a segment's tokens: the word after each `<<<`.
pub(super) fn here_string_targets(tokens: &[&Token]) -> Vec<String> {
    tokens
        .windows(2)
        .filter(|w| w[0].kind == Kind::Op && !w[0].dup && w[0].text.ends_with("<<<"))
        .filter(|w| w[1].kind == Kind::Word)
        .map(|w| w[1].text.clone())
        .collect()
}

/// What a bare `cat` prints: its stdin, fed by a heredoc or here-string, unless a file operand other than `-` means
/// it reads no stdin.
fn cat_printed(cmd: &Command, input: Input) -> Option<String> {
    let mut named = cmd
        .operands
        .iter()
        .filter(|w| !w.text.starts_with('-') || w.text == "-")
        .peekable();
    if named.peek().is_some() && !named.any(|w| w.text == "-") {
        return None;
    }
    input.text()
}

/// The text `words` print, which a shell may read from a pipe or a process substitution: echo's and printf's
/// operands, and what a bare `cat` or a `tee` prints from the heredoc or here-string fed to it. Any other source
/// (`cat gen.sh`, `curl …`) is not knowable.
pub(super) fn printed(words: &[&Token], input: Input) -> Option<String> {
    let cmd = resolve(words)?;
    let join = |ops: &[&Token]| {
        ops.iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    match cmd.base.as_str() {
        "cat" => cat_printed(&cmd, input),
        // tee prints its stdin; the files it names are outputs
        "tee" => input.text(),
        "echo" => {
            let skip = cmd
                .operands
                .iter()
                .take_while(|w| {
                    w.text.len() > 1
                        && w.text.starts_with('-')
                        && w.text[1..].chars().all(|c| "neE".contains(c))
                })
                .count();
            Some(join(&cmd.operands[skip..]))
        }
        "printf" => Some(join(&cmd.operands)),
        _ => None,
    }
}

/// What the first command of a process substitution (`<(…)`) prints, with the heredocs and here-strings it opens.
pub(super) fn procsub_printed(inner: &str) -> Option<String> {
    let (tokens, _) = tokenize(inner);
    let first: Vec<&Token> = tokens
        .iter()
        .take_while(|t| t.kind != Kind::Sep)
        .filter(|t| t.kind != Kind::Heredoc)
        .collect();
    // a body opened on the first line follows that line's newline separator
    let seg = first.first().map(|t| t.seg);
    let heredocs: Vec<&Token> = tokens
        .iter()
        .filter(|t| t.kind == Kind::Heredoc && Some(t.seg) == seg)
        .collect();
    let here_strings = here_string_targets(&first);
    let input = Input {
        heredocs: &heredocs,
        here_strings: &here_strings,
    };
    printed(&command_words(&first), input)
}

/// The text piped into segment `s`, when it is knowable: what the nearest segment before the pipe prints, read
/// through a `tee` or a bare `cat` that only passes on the text piped into it. Each step goes to an earlier segment.
pub(super) fn piped_text(s: usize, segs: &Segments) -> Option<String> {
    let mut seg = s;
    loop {
        let (op, prev) = segs.preceding(seg);
        if !matches!(op, Some("|" | "|&")) {
            return None;
        }
        let prev = prev?;
        let tokens = segs.tokens_of(prev);
        let here_strings = here_string_targets(tokens);
        let input = Input {
            heredocs: segs.heredocs_of(prev),
            here_strings: &here_strings,
        };
        let words = command_words(tokens);
        if let Some(text) = printed(&words, input) {
            return Some(text);
        }
        let cmd = resolve(&words)?;
        let passes_on = input.text().is_none()
            && (cmd.base == "tee"
                || cmd.base == "cat" && cmd.operands.iter().all(|w| w.text.starts_with('-')));
        if !passes_on {
            return None;
        }
        seg = prev;
    }
}
