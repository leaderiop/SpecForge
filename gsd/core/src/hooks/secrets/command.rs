//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`WRAPPERS`, `skipWrapperArgs`, `resolveCommand`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The command a segment's words run, past the reserved words, assignments and wrappers in front of it.
//!
//! #5627: the command word is found past each wrapper's own options (`WRAPPERS`). gsd-core
//! v1.24.0 (#5852): sudo's `-a`, `-c`, `--auth-type` and `--login-class` and doas's `-a` take a value too, and
//! sudo's exact no-value long options (`flags`) win over a prefix match, so `--login` is never `--login-class`.
//! gsd-core v1.24.0 #5514: the words of an `env -S`/`--split-string` string stand where the option stood
//! (`env_split`), and a shell reserved word before the command (`then`, `!`, `do`) hides nothing, where upstream takes
//! it as the command word (`[env-split-string-reserved-word]`). What stays open, as upstream says: a wrapper, or a
//! wrapper option taking a separate value, the table does not list.

use super::env_split;
use super::names::last_segment;
use super::rereaders::{MAX_NESTING_DEPTH, Unread, hold};
use super::shell::Token;

/// What `resolve` steps over after a wrapper: `short` letters and `long` options that take a separate value word,
/// leading `VAR=value` words (`assigns`) and positional `operands` (timeout's DURATION). `flags` are the long options
/// that take no value, matched exactly before any prefix of `long` (getopt_long prefers an exact match). `split` is
/// the option whose value env splits into the words it runs (`-S`, `--split-string`). From the man pages; a wrong
/// entry fails open (the option's value becomes the command word).
struct Wrapper {
    short: &'static str,
    long: &'static [&'static str],
    flags: &'static [&'static str],
    assigns: bool,
    operands: usize,
    split: Option<(char, &'static str)>,
}

const BARE: Wrapper = Wrapper {
    short: "",
    long: &[],
    flags: &[],
    assigns: false,
    operands: 0,
    split: None,
};
/// The `WRAPPERS` that are zsh's own precommand modifiers and `repeat`, read as such only where the shell reads a
/// command.
const ZSH_MODIFIERS: [&str; 4] = ["noglob", "nocorrect", "-", "repeat"];

const WRAPPERS: [(&str, Wrapper); 18] = [
    (
        "sudo",
        Wrapper {
            short: "aCcDghpRrTtUu",
            long: &[
                "--auth-type",
                "--close-from",
                "--login-class",
                "--chdir",
                "--group",
                "--host",
                "--prompt",
                "--chroot",
                "--role",
                "--command-timeout",
                "--type",
                "--other-user",
                "--user",
            ],
            flags: &[
                "--askpass",
                "--background",
                "--bell",
                "--edit",
                "--help",
                "--list",
                "--login",
                "--non-interactive",
                "--preserve-env",
                "--preserve-groups",
                "--remove-timestamp",
                "--reset-timestamp",
                "--set-home",
                "--shell",
                "--stdin",
                "--validate",
                "--version",
            ],
            ..BARE
        },
    ),
    (
        "doas",
        Wrapper {
            short: "aCu",
            ..BARE
        },
    ),
    (
        "env",
        Wrapper {
            short: "uCSaP",
            long: &["--unset", "--chdir", "--split-string", "--argv0"],
            assigns: true,
            split: Some(('S', "--split-string")),
            ..BARE
        },
    ),
    (
        "nice",
        Wrapper {
            short: "n",
            long: &["--adjustment"],
            ..BARE
        },
    ),
    ("nohup", BARE),
    ("command", BARE),
    // zsh's precommand modifiers, where upstream takes them as the command word (`[env-split-string-reserved-word]`)
    ("noglob", BARE),
    ("nocorrect", BARE),
    ("-", BARE),
    (
        "repeat",
        Wrapper {
            operands: 1,
            ..BARE
        },
    ),
    (
        "time",
        Wrapper {
            short: "fo",
            long: &["--format", "--output"],
            ..BARE
        },
    ),
    (
        "timeout",
        Wrapper {
            short: "sk",
            long: &["--signal", "--kill-after"],
            operands: 1,
            ..BARE
        },
    ),
    (
        "stdbuf",
        Wrapper {
            short: "ioe",
            long: &["--input", "--output", "--error"],
            ..BARE
        },
    ),
    ("setsid", BARE),
    // `busybox sh -c`, `chroot NEWROOT cmd` and `flock FILE cmd` run the command that follows (#6114)
    ("busybox", BARE),
    (
        "chroot",
        Wrapper {
            long: &["--userspec", "--groups"],
            operands: 1,
            ..BARE
        },
    ),
    (
        "flock",
        Wrapper {
            short: "wE",
            long: &["--timeout", "--wait", "--conflict-exit-code"],
            operands: 1,
            ..BARE
        },
    ),
    ("exec", Wrapper { short: "a", ..BARE }),
];
pub(super) const NON_READING: [&str; 16] = [
    "test", "[", "[[", "ls", "stat", "touch", "rm", "chmod", "chown", "mkdir", "basename",
    "dirname", "realpath", "file", "echo", "printf",
];
/// bash's reserved words that may stand before a simple command where a command starts (`{` is a separator here, and
/// `time` a wrapper).
const RESERVED: [&str; 9] = [
    "!", "if", "then", "else", "elif", "while", "until", "do", "coproc",
];

/// The variable a word sets and the value it gives it: `NAME=value`, `NAME+=value`, `NAME[sub]=value` (upstream's
/// `ASSIGNMENT_PREFIX_RE`), which bash, zsh and ksh take before a command as they take a plain one.
pub(super) fn assignment(text: &str) -> Option<(&str, &str)> {
    let (left, value) = text.split_once('=')?;
    let left = left.strip_suffix('+').unwrap_or(left);
    let name = match left.split_once('[') {
        Some((name, sub)) if sub.ends_with(']') && !sub[..sub.len() - 1].contains(']') => name,
        Some(_) => return None,
        None => left,
    };
    let valid = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some((name, value))
}

fn is_assignment(text: &str) -> bool {
    assignment(text).is_some()
}

/// A command word after its assignments and prefixes: the word, its basename and its operands, and the assignments
/// before it, its own and those a wrapper (env) takes, an `env -S` string's among them.
pub(super) struct Command<'a> {
    pub word: &'a Token,
    pub base: String,
    pub operands: Vec<&'a Token>,
    pub assigns: Vec<&'a Token>,
}

/// How many words the wrapper option `word` occupies: 2 when it takes a separate value word, else 1.
fn option_width(word: &str, w: &Wrapper) -> usize {
    if word.starts_with("--") {
        // getopt_long takes an exact match over a longer option it prefixes (`sudo --login` is not
        // `--login-class`), else any unambiguous prefix (`--adj 5`).
        let valued = !word.contains('=')
            && !w.flags.contains(&word)
            && word.len() > 2
            && w.long.iter().any(|l| l.starts_with(word));
        return if valued { 2 } else { 1 };
    }
    let valued = word
        .char_indices()
        .skip(1)
        .find(|&(_, c)| w.short.contains(c));
    // `-n5` carries its value; a valued letter last takes the next word.
    1 + usize::from(valued.is_some_and(|(i, _)| i + 1 == word.len()))
}

/// The string env splits when `word` is its split option: `Some(Some(value))` attached (`-Sv`, `--split-string=v`,
/// `-iSv`), `Some(None)` when it is the next word, `None` for any other word (upstream's `splitOptionValue`).
fn split_value<'t>(word: &'t str, w: &Wrapper) -> Option<Option<&'t str>> {
    let (short, long) = w.split?;
    if word.starts_with("--") {
        let (name, value) = word
            .split_once('=')
            .map_or((word, None), |(n, v)| (n, Some(v)));
        return (name.len() > 2 && long.starts_with(name)).then_some(value);
    }
    // the first valued letter takes the rest of the word: another letter's value is not a split string
    let (i, c) = word
        .char_indices()
        .skip(1)
        .find(|&(_, c)| w.short.contains(c))?;
    let rest = &word[i + c.len_utf8()..];
    (c == short).then_some((!rest.is_empty()).then_some(rest))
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
fn skip_wrapper_args(
    pending: &mut Vec<At>,
    assigns: &mut Vec<At>,
    words: &[&Token],
    split: &mut Vec<Token>,
    w: &Wrapper,
) {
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
            let width = option_width(text, w);
            let string = split_value(text, w).map(|v| v.map(str::to_string));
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
                _ if width == 2 => {
                    pending.pop();
                }
                _ => {}
            }
        } else {
            break;
        }
    }
    for _ in 0..w.operands {
        pending.pop();
    }
    // `timeout 5 -- cmd`: some getopt builds still accept `--` after DURATION.
    if w.operands > 0
        && pending
            .last()
            .is_some_and(|&a| at(words, split, a).text == "--")
    {
        pending.pop();
    }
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
    let mut pending: Vec<At> = (0..words.len()).rev().map(At::Own).collect();
    let text =
        |pending: &[At], split: &[Token]| pending.last().map(|&a| at(words, split, a).text.clone());
    // a reserved word stands only where a command starts, so every one is before any assignment or wrapper
    while text(&pending, split).is_some_and(|t| RESERVED.contains(&t.as_str())) {
        pending.pop();
    }
    let mut assigns = Vec::new();
    while text(&pending, split).is_some_and(|t| is_assignment(&t)) {
        assigns.extend(pending.pop());
    }
    // zsh's modifiers are the shell's: after a wrapper that runs a program they are that program's name (`env -- -
    // cat .env` runs a `-` on macOS, which `rereaders` also reads as GNU env's `-i`; a `-` among env's options is its
    // `-i`, `skip_wrapper_args`)
    let mut program = false;
    while let Some(word) = text(&pending, split) {
        let base = last_segment(&word).to_lowercase();
        let Some((_, w)) = WRAPPERS.iter().find(|(name, _)| *name == base) else {
            break;
        };
        let modifier = ZSH_MODIFIERS.contains(&base.as_str());
        if program && modifier {
            break;
        }
        program |= !modifier;
        pending.pop();
        skip_wrapper_args(&mut pending, &mut assigns, words, split, w);
        // `flock FILE -c CMD` runs `$SHELL -c CMD` (util-linux): the shell stands before the `-c`
        if let Some(&top) = pending.last()
            && base == "flock"
            && matches!(at(words, split, top).text.as_str(), "-c" | "--command")
        {
            let (seg, level) = (at(words, split, top).seg, at(words, split, top).split);
            split.push(Token::split_word("sh".into(), seg, level));
            pending.push(At::Split(split.len() - 1));
        }
    }
    let head = pending.pop()?;
    let split: &'a [Token] = split;
    Some(Command {
        word: at(words, split, head),
        base: last_segment(&at(words, split, head).text).to_lowercase(),
        operands: pending.iter().rev().map(|&a| at(words, split, a)).collect(),
        assigns: assigns.iter().map(|&a| at(words, split, a)).collect(),
    })
}
