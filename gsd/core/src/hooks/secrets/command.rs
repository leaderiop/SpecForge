//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`WRAPPERS`, `skipWrapperArgs`, `resolveCommand`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The command a segment's words run, past the reserved words, assignments and wrappers in front of it.
//!
//! #5627: the command word is found past each wrapper's own options (`WRAPPERS`). gsd-core
//! v1.24.0 (#5852): sudo's `-a`, `-c`, `--auth-type` and `--login-class` and doas's `-a` take a value too, and
//! sudo's exact no-value long options (`flags`) win over a prefix match, so `--login` is never `--login-class`.
//! gsd-core v1.24.0 #5514: the words of an `env -S`/`--split-string` string stand where the option stood
//! (`env_split`), and a shell reserved word before the command (`then`, `!`, `do`) hides nothing, where upstream takes
//! it as the command word (`[env-split-string-reserved-word]`). The table is `wrappers`, swept wider than upstream's;
//! what stays open, as upstream says: a wrapper, or a wrapper option taking a separate value, the table does not list.

use std::borrow::Cow;
use std::sync::OnceLock;

use super::env_split;
use super::grammar::{RESERVED, assignment};
use super::names::last_segment;
use super::rereaders::{MAX_NESTING_DEPTH, Unread, hold};
use super::shell::Token;
use super::wrappers::{WRAPPERS, Wrapper, ZSH_MODIFIERS};

pub(super) const NON_READING: [&str; 16] = [
    "test", "[", "[[", "ls", "stat", "touch", "rm", "chmod", "chown", "mkdir", "basename",
    "dirname", "realpath", "file", "echo", "printf",
];
fn is_assignment(text: &str) -> bool {
    assignment(text).is_some()
}

/// A command word after its assignments and prefixes: the word, its basename and its operands, and the assignments
/// before it, its own and those a wrapper (env) takes, an `env -S` string's among them.
pub(super) struct Command<'a> {
    pub word: &'a Token,
    pub base: Cow<'a, str>,
    pub operands: Vec<&'a Token>,
    pub assigns: Vec<&'a Token>,
}

/// Whether `list` names `word`, each name's length and first byte compared before its bytes: every command word is
/// looked up in several lists, and most are in none.
pub(super) fn listed(list: &[&str], word: &str) -> bool {
    let w = word.as_bytes();
    list.iter().any(|n| {
        let n = n.as_bytes();
        n.len() == w.len() && n.first() == w.first() && n == w
    })
}

/// The entry of `WRAPPERS` named `name`, among those with its first byte: every command word is looked up, most
/// of them no wrapper, so the few names a byte starts are all it compares.
fn wrapper(name: &str) -> Option<&'static (&'static str, Wrapper)> {
    static BY_FIRST: OnceLock<Vec<Vec<&'static (&'static str, Wrapper)>>> = OnceLock::new();
    let by_first = BY_FIRST.get_or_init(|| {
        let mut all = vec![Vec::new(); 256];
        for entry in &WRAPPERS {
            all[usize::from(entry.0.as_bytes()[0])].push(entry);
        }
        all
    });
    let first = *name.as_bytes().first()?;
    by_first[usize::from(first)]
        .iter()
        .find(|(n, _)| *n == name)
        .copied()
}

/// The text of the word on top of `pending`, the next one `resolve` reads.
fn top<'s>(words: &[&'s Token], split: &'s [Token], pending: &[At]) -> Option<&'s str> {
    pending.last().map(|&a| at(words, split, a).text.as_str())
}

/// `word` lowercased as `str::to_lowercase` does it, with no copy when it is already: an ASCII word with no capital.
fn lowercase(word: &str) -> Cow<'_, str> {
    if word
        .bytes()
        .any(|b| b.is_ascii_uppercase() || !b.is_ascii())
    {
        Cow::Owned(word.to_lowercase())
    } else {
        Cow::Borrowed(word)
    }
}

/// A word `resolve` reads: the line's `words[k]`, or `split[k]`, a word an `env -S` string split into.
#[derive(Clone, Copy)]
enum At {
    Own(usize),
    Split(usize),
}

fn at<'t>(words: &[&'t Token], split: &'t [Token], a: At) -> &'t Token {
    match a {
        At::Own(k) => words[k],
        At::Split(k) => &split[k],
    }
}

/// Pops a wrapper's own options, assignments and operands (`-n 5`, `-i A=1`, `--`) off `pending`, the words still to
/// read with the next one last. A split option's string is split under the reading in force (`env_split`) and its
/// words pushed where it stood, so env goes on reading options among them; the unsplit reading skips it as a value.
/// Returns what it saw: whether any option, and whether one that starts a shell (`Wrapper::shell`).
fn skip_wrapper_args(
    pending: &mut Vec<At>,
    assigns: &mut Vec<At>,
    words: &[&Token],
    split: &mut Vec<Token>,
    w: &Wrapper,
) -> Seen {
    let mut seen = Seen::default();
    for _ in 0..w.leading {
        pending.pop();
    }
    let (mut options_ended, mut assigned) = (false, false);
    while let Some(&top) = pending.last() {
        let word = at(words, split, top);
        let text = word.text.as_str();
        if w.assigns && is_assignment(text) {
            assigned = true;
            assigns.extend(pending.pop());
        } else if w.assigns && !options_ended && !assigned && text == "-" {
            // POSIX's `-`, env's `-i`: macOS env takes one anywhere among its options (`env -u X - cmd`)
            pending.pop();
        } else if !options_ended && text == "--" {
            options_ended = true;
            pending.pop();
        } else if !options_ended && text.len() > 1 && text.starts_with('-') {
            let width = w.width(text);
            seen.option = true;
            seen.shell |= starts_shell(text, w);
            let string = w.split_value(text).map(|v| v.map(str::to_string));
            let (seg, level) = (word.seg, word.split);
            pending.pop();
            if string.is_some() {
                env_split::seen();
            }
            match (string, env_split::reading()) {
                (Some(Some(value)), Some(d)) => push_split(pending, split, &value, seg, level, d),
                (Some(None), Some(d)) => {
                    if let Some(next) = pending.pop() {
                        let v = at(words, split, next);
                        let (value, seg, level) = (v.text.clone(), v.seg, v.split);
                        push_split(pending, split, &value, seg, level, d);
                    }
                }
                _ => {
                    for _ in 1..width {
                        pending.pop();
                    }
                }
            }
        } else {
            break;
        }
    }
    for _ in 0..w.operands {
        let numeric = |a: &At| {
            let t = &at(words, split, *a).text;
            !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())
        };
        if !w.numeric || pending.last().is_some_and(numeric) {
            pending.pop();
        }
    }
    // `timeout 5 -- cmd`: some getopt builds still accept `--` after DURATION.
    if w.operands > 0
        && pending
            .last()
            .is_some_and(|&a| at(words, split, a).text == "--")
    {
        pending.pop();
    }
    seen
}

/// What a wrapper's options said (`skip_wrapper_args`).
#[derive(Default)]
struct Seen {
    option: bool,
    shell: bool,
}

/// Whether the wrapper option `word` makes it start a shell when no command follows: a listed word, or a short
/// option's letter in a cluster (`sudo -is`).
fn starts_shell(word: &str, w: &Wrapper) -> bool {
    w.shell.iter().any(|o| {
        *o == word || o.len() == 2 && !word.starts_with("--") && word[1..].contains(&o[1..])
    })
}

/// Pushes the words env splits `value` into onto `pending`, the first last, each one string deeper than `level`. A
/// string nested past `MAX_NESTING_DEPTH` is not split: it is held as too nested.
fn push_split(
    pending: &mut Vec<At>,
    split: &mut Vec<Token>,
    value: &str,
    seg: usize,
    level: usize,
    d: env_split::Dialect,
) {
    if level + 1 > MAX_NESTING_DEPTH {
        hold(Unread::Splits);
        return;
    }
    for text in env_split::split(value, d).into_iter().rev() {
        split.push(Token::split_word(text, seg, level + 1));
        pending.push(At::Split(split.len() - 1));
    }
}

#[cfg(test)]
thread_local! {
    /// The words handed to `resolve` on this thread: a test bounds the wrapper walk's work by it (#5628).
    pub(super) static RESOLVED_WORDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The command `words` run: past the reserved words before it, its assignments and the wrappers in front of it, each
/// with its own options (`sudo -u root`, `env -i A=1`, `timeout -s KILL 5`, `env -S 'cmd …'`); `None` when nothing
/// but those remains. The words an `env -S` string splits into are kept in `split`, which the command borrows.
pub(super) fn resolve<'a>(words: &[&'a Token], split: &'a mut Vec<Token>) -> Option<Command<'a>> {
    #[cfg(test)]
    RESOLVED_WORDS.with(|n| n.set(n.get() + words.len()));
    // most commands: a first word that is no reserved word, assignment or wrapper is the command word, with no walk
    if let Some((&head, operands)) = words.split_first() {
        let base = lowercase(last_segment(&head.text));
        if !listed(&RESERVED, &head.text) && !is_assignment(&head.text) && wrapper(&base).is_none()
        {
            return Some(Command {
                word: head,
                base,
                operands: operands.to_vec(),
                assigns: Vec::new(),
            });
        }
    }
    let mut pending: Vec<At> = (0..words.len()).rev().map(At::Own).collect();
    // a reserved word stands only where a command starts, so every one is before any assignment or wrapper
    while top(words, split, &pending).is_some_and(|t| listed(&RESERVED, t)) {
        pending.pop();
    }
    let mut assigns = Vec::new();
    while top(words, split, &pending).is_some_and(is_assignment) {
        assigns.extend(pending.pop());
    }
    // zsh's modifiers are the shell's: after a wrapper that runs a program they are that program's name (`env -- -
    // cat .env` runs a `-` on macOS, which `rereaders` also reads as GNU env's `-i`; a `-` among env's options is its
    // `-i`, `skip_wrapper_args`)
    let mut program = false;
    while let Some(word) = top(words, split, &pending) {
        let base = lowercase(last_segment(word));
        let Some((name, w)) = wrapper(&base) else {
            break;
        };
        let modifier = ZSH_MODIFIERS.contains(name);
        if program && modifier {
            break;
        }
        program |= !modifier;
        let wrapper = pending.pop()?;
        let (seg, level) = (
            at(words, split, wrapper).seg,
            at(words, split, wrapper).split,
        );
        let seen = skip_wrapper_args(&mut pending, &mut assigns, words, split, w);
        // `runcon CONTEXT cmd`: with no option, the first word is the context
        if *name == "runcon" && !seen.option {
            pending.pop();
        }
        // `flock FILE -c CMD` runs `$SHELL -c CMD` (util-linux): the shell stands before the `-c`; `sudo -s`,
        // `doas -s` and `fakeroot` with no command start a shell that reads its input
        let flock_script = pending.last().is_some_and(|&top| {
            *name == "flock" && matches!(at(words, split, top).text.as_str(), "-c" | "--command")
        });
        let shell = pending.is_empty() && (seen.shell || w.shell.contains(&"*"));
        if flock_script || shell {
            split.push(Token::split_word("sh".into(), seg, level));
            pending.push(At::Split(split.len() - 1));
        }
    }
    let head = pending.pop()?;
    let split: &'a [Token] = split;
    Some(Command {
        word: at(words, split, head),
        base: lowercase(last_segment(&at(words, split, head).text)),
        operands: pending.iter().rev().map(|&a| at(words, split, a)).collect(),
        assigns: assigns.iter().map(|&a| at(words, split, a)).collect(),
    })
}
