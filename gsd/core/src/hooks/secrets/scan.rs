//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`findSecretRead` and the scans it calls), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! Which operand of which command of a shell line reads a secret file, and the spawn of the debugger as a CLI process.
//! Anything that runs a nested script (`eval`, `sh -c`, `source <(…)`, `xargs`, `git -c alias.x=!…`, a piped `sh`)
//! is scanned again, three levels deep, and a deeper one is held as too nested (gsd-core v1.24.0 #6136); a command
//! another program starts (`xargs sudo sh -c`, `find -exec`, `watch -x`) is judged as the command it is (`rereaders`,
//! gsd-core v1.24.0 #6114).
//!
//! #5627: the command word is found past each wrapper's own options (`WRAPPERS`). gsd-core
//! v1.24.0 (#5852): sudo's `-a`, `-c`, `--auth-type` and `--login-class` and doas's `-a` take a value too, and
//! sudo's exact no-value long options (`flags`) win over a prefix match, so `--login` is never `--login-class`.
//! gsd-core v1.24.0 #5514: the words of an `env -S`/`--split-string` string stand where the option stood
//! (`env_split`), and a shell reserved word before the command (`then`, `!`, `do`) hides nothing, where upstream takes
//! it as the command word (`[env-split-string-reserved-word]`). What stays open, as upstream says: a wrapper, or a
//! wrapper option taking a separate value, the table does not list.

use std::collections::BTreeMap;

use super::ansi_c;
use super::env_split;
use super::feeds::{self, Input};
use super::git::{name_only, scan_git_config};
use super::heredoc;
use super::names::{expand_operand_word, last_segment, names_secret_operand};
use super::params::{self, find_secret_read_with_defaults};
use super::rereaders::{MAX_NESTING_DEPTH, Rerun, Unread, hold, reruns, shell_args, too_deep};
use super::shell::{Kind, Reading, Token, reading, stopped, tokenize, with_reading};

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

fn is_assignment(text: &str) -> bool {
    let Some((name, _)) = text.split_once('=') else {
        return false;
    };
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A command word after its assignments and prefixes: the word, its basename and its operands.
pub(super) struct Command<'a> {
    pub word: &'a Token,
    pub base: String,
    pub operands: Vec<&'a Token>,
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
fn skip_wrapper_args(pending: &mut Vec<At>, words: &[&Token], split: &mut Vec<Token>, w: &Wrapper) {
    let (mut options_ended, mut assigned) = (false, false);
    while let Some(&top) = pending.last() {
        let word = at(words, split, top);
        let text = word.text.as_str();
        if w.assigns && is_assignment(text) {
            assigned = true;
            pending.pop();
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
    while text(&pending, split).is_some_and(|t| is_assignment(&t)) {
        pending.pop();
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
        skip_wrapper_args(&mut pending, words, split, w);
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
    })
}

/// Whether an operand names a secret file: `@file`, `--opt=file`, and in a single-dash word (`-2if.env`) both the
/// two-character strip and the value after the run of option characters (`-if.env`, `-nf=.env`; #5046). At most
/// three name checks, whatever the word's length. The run also swallows a value's leading letters and digits, so
/// `-fapp.env` is denied although `cat app.env` is not: upstream's fail-safe false positive, pinned in the tests.
pub(super) fn operand_names_secret(text: &str) -> bool {
    let v = text.strip_prefix('@').unwrap_or(text);
    if v.starts_with("--") {
        return names_secret_operand(v.split_once('=').map_or(v, |(_, value)| value));
    }
    let mut cs = v.chars();
    let (Some('-'), Some(second), Some(_)) = (cs.next(), cs.next(), cs.next()) else {
        return names_secret_operand(v);
    };
    if second == '-' {
        return names_secret_operand(v);
    }
    if names_secret_operand(&v[1 + second.len_utf8()..]) {
        return true;
    }
    // An ASCII run, so `end` is a char boundary.
    let end = 1 + v[1..].bytes().take_while(u8::is_ascii_alphanumeric).count();
    if end > 2 && names_secret_operand(&v[end..]) {
        return true;
    }
    v.as_bytes().get(end) == Some(&b'=') && names_secret_operand(&v[end + 1..])
}

/// The segments of a line, for the scans that look at the command before a pipe.
pub(super) struct Segments<'a> {
    by_seg: BTreeMap<usize, Vec<&'a Token>>,
    sep_after: BTreeMap<usize, &'a str>,
    heredocs: BTreeMap<usize, Vec<&'a Token>>,
}

impl Segments<'_> {
    /// `(operator, previous segment)` before segment `s`: the last non-grouping separator, and the nearest earlier
    /// segment that holds a word.
    pub(super) fn preceding(&self, s: usize) -> (Option<&str>, Option<usize>) {
        let Some(prev) = (0..s).rev().find(|p| {
            self.by_seg
                .get(p)
                .is_some_and(|ts| ts.iter().any(|t| t.kind == Kind::Word))
        }) else {
            return (None, None);
        };
        let op = (prev..s)
            .filter_map(|q| self.sep_after.get(&q).copied())
            .rfind(|t| !["(", ")", "{", "}"].contains(t));
        (op, Some(prev))
    }

    /// The tokens of segment `seg` but its heredoc bodies: words and redirection operators.
    pub(super) fn tokens_of(&self, seg: usize) -> &[&Token] {
        self.by_seg.get(&seg).map(Vec::as_slice).unwrap_or_default()
    }

    /// The heredoc bodies segment `seg` opens.
    pub(super) fn heredocs_of(&self, seg: usize) -> &[&Token] {
        self.heredocs
            .get(&seg)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(super) fn words_of(&self, seg: usize) -> Vec<&Token> {
        self.by_seg
            .get(&seg)
            .map(|ts| {
                ts.iter()
                    .copied()
                    .filter(|t| t.kind == Kind::Word)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// A shell given no `-c`: the script file it runs (a `<( )` rebuilt), else its input. `-s` keeps the input as the
/// script, and the operands after it are its positional parameters (gsd-core v1.24.0 #6182).
fn scan_shell_input(
    operands: &[&Token],
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
) -> Option<String> {
    let args = shell_args(operands);
    let file = args
        .operand
        .filter(|_| !args.stdin)
        .map(|k| operands[k])
        .filter(|f| !feeds::is_stdin_path(&f.text));
    if let Some(f) = file {
        let texts = f.procsub.as_deref().and_then(feeds::procsub_printed);
        return texts?
            .iter()
            .find_map(|src| find_secret_read_with_defaults(src, depth + 1));
    }
    scan_input(input, s, segs, depth)
}

/// The first secret file the script fed to segment `s`'s stdin reads: its heredocs, its here-strings (and what a `<`
/// from a process substitution prints), or the text piped into it.
fn scan_input(input: Input, s: usize, segs: &Segments, depth: usize) -> Option<String> {
    for h in input.heredocs {
        if let Some(hit) = find_secret_read_with_defaults(&h.text, depth + 1) {
            return Some(hit);
        }
    }
    for hs in input.here_strings {
        if let Some(hit) = find_secret_read_with_defaults(hs, depth + 1) {
            return Some(hit);
        }
    }
    let texts = feeds::piped_text(s, segs)?;
    texts
        .iter()
        .find_map(|src| find_secret_read_with_defaults(src, depth + 1))
}

/// The first secret file `command` reads, as it is written: under each reading of its dollar-quoting when it holds
/// some (`ansi_c::each_shell`).
pub(super) fn find_secret_read(command: &str, depth: usize) -> Option<String> {
    if stopped() || too_deep(command, depth) {
        return None;
    }
    let hit = ansi_c::each_shell(command, || scan_command(command, depth));
    // The scan with the `${…}` reader off, whose verdict stands (upstream's `readAsBefore`): where the shell's grammar
    // outruns the reader (a `#` comment or a `case` pattern's `)` in a `$( )` in a `${…}`) the reader can end one later
    // than the shell and miss a read the simple end finds.
    let reader_ran =
        depth == 0 && !reading().as_before && command.replace("\\\n", "").contains("${");
    if hit.is_none() && reader_ran && !stopped() {
        return with_reading(
            Reading {
                as_before: true,
                ..reading()
            },
            || ansi_c::each_shell(command, || scan_command(command, depth)),
        );
    }
    hit
}

/// One reading of `find_secret_read`.
fn scan_command(command: &str, depth: usize) -> Option<String> {
    let (tokens, nested) = tokenize(command);
    if stopped() {
        return None;
    }
    for sub in &nested {
        if let Some(hit) = find_secret_read(sub, depth + 1) {
            return Some(hit);
        }
    }
    let mut segs = Segments {
        by_seg: BTreeMap::new(),
        sep_after: BTreeMap::new(),
        heredocs: BTreeMap::new(),
    };
    let mut max_seg = 0;
    for t in &tokens {
        max_seg = max_seg.max(t.seg);
        match t.kind {
            Kind::Sep => {
                segs.sep_after.insert(t.seg, t.text.as_str());
            }
            Kind::Heredoc => segs.heredocs.entry(t.seg).or_default().push(t),
            _ => segs.by_seg.entry(t.seg).or_default().push(t),
        }
    }
    for s in 0..=max_seg {
        if stopped() {
            return None;
        }
        let Some(seg_tokens) = segs.by_seg.get(&s) else {
            continue;
        };
        let (mut words, mut here_strings) = (Vec::new(), Vec::new());
        let mut k = 0;
        while k < seg_tokens.len() {
            let t = seg_tokens[k];
            k += 1;
            if t.kind != Kind::Op {
                words.push(t);
            } else if !t.dup
                && let Some(target) = seg_tokens.get(k).filter(|n| n.kind == Kind::Word)
            {
                k += 1;
                let fed = target
                    .procsub
                    .as_deref()
                    .filter(|_| matches!(t.text.as_str(), "<" | "0<"))
                    .and_then(feeds::procsub_printed);
                if t.text.ends_with("<<<") {
                    here_strings.push(target.text.clone());
                } else if let Some(texts) = fed {
                    // a `<` from a process substitution feeds stdin what it prints, as a here-string does
                    here_strings.extend(texts);
                } else if t.read && names_secret_operand(&target.text) {
                    return Some(target.text.clone());
                } else if t.read && params::matching(&target.text, names_secret_operand).is_some() {
                    // the denial names the word as written, as upstream's does (#6132)
                    return Some(target.text.clone());
                } else if t.read
                    && let Some(word) = braced(target).into_iter().find(|w| names_secret_operand(w))
                {
                    return Some(word);
                }
            }
        }
        let mut split = Vec::new();
        let Some(cmd) = resolve(&words, &mut split) else {
            continue;
        };
        let input = Input {
            heredocs: segs.heredocs_of(s),
            here_strings: &here_strings,
        };
        if let Some(hit) = judge_command(&cmd, input, s, &segs, depth, 0)
            .or_else(|| judge_word_defaults(&cmd, input, s, &segs, depth))
            .or_else(|| judge_word_braces(&cmd, input, s, &segs, depth))
        {
            return Some(hit);
        }
    }
    None
}

/// The first secret file `cmd` reads when its command word's `${…}` defaults expand (#6132): `${x:-cat} .env` runs
/// cat, and `${x:-/bin/sh -c 'cat .env'}` a shell, so each variant is split into the words it holds, put before the
/// operands, and judged as the command it makes.
fn judge_word_defaults(
    cmd: &Command,
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
) -> Option<String> {
    let hit = std::cell::RefCell::new(None);
    params::matching(&cmd.word.text, |variant| {
        let (tokens, _) = tokenize(variant);
        let mut words: Vec<&Token> = tokens.iter().filter(|t| t.kind == Kind::Word).collect();
        words.extend(cmd.operands.iter().copied());
        let found = resolve(&words, &mut Vec::new())
            .and_then(|started| judge_command(&started, input, s, segs, depth, 0));
        let found_one = found.is_some();
        *hit.borrow_mut() = found;
        found_one
    });
    hit.into_inner()
}

/// The first secret file `cmd` reads when its command word brace-expands to more than one word (`{cat,.env}` runs
/// `cat .env`): the words are put before the operands and judged as the command they make.
fn judge_word_braces(
    cmd: &Command,
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
) -> Option<String> {
    let words = braced(cmd.word);
    if words.len() < 2 {
        return None;
    }
    let made: Vec<Token> = words
        .into_iter()
        .map(|w| Token::split_word(w, cmd.word.seg, cmd.word.split))
        .collect();
    let mut all: Vec<&Token> = made.iter().collect();
    all.extend(cmd.operands.iter().copied());
    resolve(&all, &mut Vec::new())
        .and_then(|started| judge_command(&started, input, s, segs, depth, 0))
}

/// The words `word` brace-expands to, when it holds an unquoted `{` (`Token::braces`): bash and zsh expand `{a,b}` and
/// `{a..z}` before the command runs (`[operand-brace-expansion]`). Empty for any other word, and for one past what the
/// expander reads, which holds the command as too complex.
pub(super) fn braced(word: &Token) -> Vec<String> {
    if !word.braces {
        return Vec::new();
    }
    expand_operand_word(&word.text).unwrap_or_else(|| {
        hold(Unread::Braces);
        Vec::new()
    })
}

/// The word, or the variant of its `${…}` defaults (#6132), by which an operand names a secret file.
pub(super) fn operand_secret(text: &str) -> Option<String> {
    if operand_names_secret(text) {
        return Some(text.to_string());
    }
    params::matching(text, operand_names_secret)
}

/// The first secret file `cmd`, the command of segment `s`, reads: in what it runs again (`rereaders`), in its
/// script and names, or as an operand. `launches` counts the commands that started it (a find action's `find`).
fn judge_command(
    cmd: &Command,
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
    launches: usize,
) -> Option<String> {
    let operands = &cmd.operands;
    let base = cmd.base.as_str();
    if base == "source" || base == "." {
        for w in operands {
            if feeds::is_stdin_path(&w.text) {
                if let Some(hit) = scan_input(input, s, segs, depth) {
                    return Some(hit);
                }
            } else if let Some(inner) = &w.procsub {
                if let Some(texts) = feeds::procsub_printed(inner)
                    && let Some(hit) = texts
                        .iter()
                        .find_map(|src| find_secret_read_with_defaults(src, depth + 1))
                {
                    return Some(hit);
                }
            } else if let Some(hit) = operand_secret(&w.text) {
                return Some(hit);
            }
        }
        return None;
    }
    for run in reruns(cmd, launches) {
        let hit = match run {
            Rerun::Script(script) => find_secret_read_with_defaults(&script, depth + 1),
            Rerun::ShellInput(operands) => scan_shell_input(&operands, input, s, segs, depth),
            // the input a segment feeds is its launcher's, not the started command's
            Rerun::Command(words) => resolve(&words, &mut Vec::new()).and_then(|started| {
                judge_command(&started, Input::default(), s, segs, depth, launches + 1)
            }),
        };
        if hit.is_some() {
            return hit;
        }
    }
    if base == "eval" {
        return None;
    }
    let hit = match base {
        "xargs" => feeds::xargs_input(operands, input, s, segs, depth),
        "git" | "git.exe" => scan_git_config(operands, depth),
        _ => None,
    };
    if hit.is_some() {
        return hit;
    }
    if let Some(hit) = feeds::request_item(cmd) {
        return Some(hit);
    }
    if NON_READING.contains(&base) {
        return None;
    }
    let exempt = name_only(base, operands);
    operands.iter().enumerate().find_map(|(k, o)| {
        // a name's first expansion is the name; any word its braces add after it is an operand (`grep {x,.env} f`)
        let name = exempt.contains(&k);
        (!name)
            .then(|| operand_secret(&o.text))
            .flatten()
            .or_else(|| {
                braced(o)
                    .iter()
                    .skip(usize::from(name))
                    .find_map(|w| operand_secret(w))
            })
    })
}

/// The same scan under the other readings of a heredoc (#5513): bash 3.2's `$( )` span and the earlier tag reading,
/// for a command that opens a heredoc; the reading where a heredoc a closed span left waiting waits for nothing
/// (#5515), when one was left so; and the earlier brace reading under the first two, when a brace or a `${` was read
/// as a tag's text (#5255). Each flag is set by any scan of the command, a body it runs again included (an `eval`
/// string's `<''<` opens a heredoc the line does not spell), so any other command is not scanned again; only the
/// default reading queues a heredoc or reads a brace tag.
pub(super) fn find_secret_read_under_other_readings(command: &str) -> Option<String> {
    let (opens, queued) = (command.contains("<<"), heredoc::queued());
    let pass = |bodies_skipped_in_spans, tags_as_words, brace_tags| {
        let r = Reading {
            bodies_skipped_in_spans,
            tags_as_words,
            brace_tags,
            orphan_bodies: false,
            ..Reading::DEFAULT
        };
        with_reading(r, || find_secret_read(command, 0))
    };
    [
        (false, true, opens),
        (true, false, opens),
        (true, true, queued),
    ]
    .into_iter()
    .filter(|&(.., runs)| runs)
    .find_map(|(skipped, words, _)| pass(skipped, words, true))
    .or_else(|| {
        heredoc::brace_tag_read()
            .then(|| pass(true, true, false).or_else(|| pass(false, true, false)))
            .flatten()
    })
}
