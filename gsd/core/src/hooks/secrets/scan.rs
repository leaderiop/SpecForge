//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`findSecretRead` and the scans it calls), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! Which operand of which command of a shell line reads a secret file, and the spawn of the debugger as a CLI process.
//! Anything that runs a nested script (`eval`, `sh -c`, `source <(…)`, `xargs`, `git -c alias.x=!…`, a piped `sh`)
//! is scanned again, three levels deep, and a deeper one is held as too nested (gsd-core v1.24.0 #6136); a command
//! another program starts (`xargs sudo sh -c`, `find -exec`, `watch -x`) is judged as the command it is (`rereaders`,
//! gsd-core v1.24.0 #6114). The command a segment's words run is found past its wrappers by `command`.

use super::ansi_c;
use super::command::{Command, NON_READING, listed, resolve};
use super::feeds::{self, Input};
use super::git::{name_only, scan_git_config};
use super::heredoc;
use super::inline;
use super::names::{expand_operand_word, names_secret_operand};
use super::params::{self, find_secret_read_with_defaults};
use super::programs;
use super::rereaders::{Judge, Rerun, Unread, hold, reruns, too_deep};
use super::shell::{Kind, Reading, Token, reading, stopped, tokenize, with_reading};
use super::startup;
use super::written;

/// The secret scan as a reader's judge: a script's read, and a file a value names.
pub(super) const SECRET: Judge = Judge {
    script: find_secret_read,
    file: operand_secret,
};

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

/// The segments of a line, for the scans that look at the command before a pipe. Each segment's tokens are a run of
/// one list ordered by segment, cut at `starts`; a segment's number counts the separators before it, so there are no
/// more segments than the line has tokens.
pub(super) struct Segments<'a> {
    /// The words and redirection operators, by segment: segment `s`'s are `tokens[starts[s]..starts[s + 1]]`.
    tokens: Vec<&'a Token>,
    starts: Vec<usize>,
    /// The heredoc bodies, cut the same way.
    heredocs: Vec<&'a Token>,
    heredoc_starts: Vec<usize>,
    sep_after: Vec<Option<&'a str>>,
}

/// `tokens` in segment order, each segment's in line order, and where each segment's run starts (`last + 2` offsets).
fn by_segment<'a>(
    tokens: impl Iterator<Item = &'a Token>,
    last: usize,
) -> (Vec<&'a Token>, Vec<usize>) {
    let mut list: Vec<&Token> = tokens.collect();
    // stable, and linear on a line already in order
    list.sort_by_key(|t| t.seg);
    let mut starts = vec![0; last + 2];
    for t in &list {
        starts[t.seg + 1] += 1;
    }
    for s in 1..starts.len() {
        starts[s] += starts[s - 1];
    }
    (list, starts)
}

impl<'a> Segments<'a> {
    /// A line's tokens by segment, and the number of its last segment.
    pub(super) fn of(tokens: &'a [Token]) -> (Self, usize) {
        let last = tokens.iter().map(|t| t.seg).max().unwrap_or(0);
        let mut sep_after = vec![None; last + 1];
        for t in tokens.iter().filter(|t| t.kind == Kind::Sep) {
            sep_after[t.seg] = Some(t.text.as_str());
        }
        let own = tokens
            .iter()
            .filter(|t| !matches!(t.kind, Kind::Sep | Kind::Heredoc));
        let (list, starts) = by_segment(own, last);
        let bodies = tokens.iter().filter(|t| t.kind == Kind::Heredoc);
        let (heredocs, heredoc_starts) = by_segment(bodies, last);
        let segs = Segments {
            tokens: list,
            starts,
            heredocs,
            heredoc_starts,
            sep_after,
        };
        (segs, last)
    }

    /// `(operator, previous segment)` before segment `s`: the last non-grouping separator, and the nearest earlier
    /// segment that holds a word.
    pub(super) fn preceding(&self, s: usize) -> (Option<&str>, Option<usize>) {
        let Some(prev) = (0..s)
            .rev()
            .find(|&p| self.tokens_of(p).iter().any(|t| t.kind == Kind::Word))
        else {
            return (None, None);
        };
        let op = self
            .sep_after
            .get(prev..s)
            .unwrap_or_default()
            .iter()
            .flatten()
            .copied()
            .rfind(|t| !matches!(t.as_bytes(), b"(" | b")" | b"{" | b"}"));
        (op, Some(prev))
    }

    /// The tokens of segment `seg` but its heredoc bodies: words and redirection operators.
    pub(super) fn tokens_of(&self, seg: usize) -> &[&Token] {
        run(&self.tokens, &self.starts, seg)
    }

    /// The heredoc bodies segment `seg` opens.
    pub(super) fn heredocs_of(&self, seg: usize) -> &[&Token] {
        run(&self.heredocs, &self.heredoc_starts, seg)
    }

    pub(super) fn words_of(&self, seg: usize) -> Vec<&Token> {
        self.tokens_of(seg)
            .iter()
            .copied()
            .filter(|t| t.kind == Kind::Word)
            .collect()
    }
}

/// Segment `seg`'s run of `list`, cut at `starts`; empty past the last segment.
fn run<'l, 'a>(list: &'l [&'a Token], starts: &[usize], seg: usize) -> &'l [&'a Token] {
    match (starts.get(seg), starts.get(seg + 1)) {
        (Some(&a), Some(&b)) => &list[a..b],
        _ => &[],
    }
}

/// The first secret file the scripts a shell given no `-c` runs read (`feeds::shell_input_texts`).
fn scan_shell_input(
    operands: &[&Token],
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
) -> Option<String> {
    feeds::shell_input_texts(operands, input, s, segs)
        .iter()
        .find_map(|src| find_secret_read_with_defaults(src, depth + 1))
}

/// The first secret file `command` reads, as it is written: under each reading of its dollar-quoting when it holds
/// some (`ansi_c::each_shell`).
pub(super) fn find_secret_read(command: &str, depth: usize) -> Option<String> {
    if stopped() || too_deep(command, depth) {
        return None;
    }
    let hit = ansi_c::each_shell(command, || whole_line(command, depth));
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
            || ansi_c::each_shell(command, || whole_line(command, depth)),
        );
    }
    hit
}

/// `scan_command`, with the line's writes forgotten when it is the whole line (`written`).
fn whole_line(command: &str, depth: usize) -> Option<String> {
    if depth == 0 {
        written::reset();
    }
    scan_command(command, depth)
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
    let (segs, max_seg) = Segments::of(&tokens);
    let mut words = Vec::new();
    for s in 0..=max_seg {
        if stopped() {
            return None;
        }
        let seg_tokens = segs.tokens_of(s);
        if seg_tokens.is_empty() {
            continue;
        }
        words.clear();
        let mut here_strings = Vec::new();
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
                    here_strings.push(target.text.to_string());
                } else if let Some(texts) = fed.or_else(|| {
                    // a `<` from a file the line wrote feeds its text (`written`)
                    matches!(t.text.as_str(), "<" | "0<")
                        .then(|| written::known(&target.text))
                        .flatten()
                }) {
                    // a `<` from a process substitution feeds stdin what it prints, as a here-string does
                    here_strings.extend(texts);
                } else if t.read && names_secret_operand(&target.text) {
                    return Some(target.text.to_string());
                } else if t.read && params::matching(&target.text, names_secret_operand).is_some() {
                    // the denial names the word as written, as upstream's does (#6132)
                    return Some(target.text.to_string());
                } else if t.read
                    && let Some(word) = braced(target).into_iter().find(|w| names_secret_operand(w))
                {
                    return Some(word);
                }
            }
        }
        // a word that sets a variable a shell or git reads as a file, or runs, wherever it stands (`startup`)
        if let Some(hit) = words
            .iter()
            .find_map(|w| startup::assigned_read(w, depth, SECRET))
        {
            return Some(hit);
        }
        let mut split = Vec::new();
        let Some(cmd) = resolve(&words, &mut split) else {
            written::record(seg_tokens, &words, None, s, &segs);
            continue;
        };
        if let Some(hit) = cmd
            .assigns
            .iter()
            .find_map(|w| startup::assigned_read(w, depth, SECRET))
        {
            return Some(hit);
        }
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
        written::record(seg_tokens, &words, Some(&cmd), s, &segs);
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
    let base = &*cmd.base;
    if base == "source" || base == "." {
        for w in operands {
            let file = !feeds::is_stdin_path(&w.text) && w.procsub.is_none();
            let hit = file.then(|| operand_secret(&w.text)).flatten().or_else(|| {
                feeds::sourced_texts(w, input, s, segs)
                    .iter()
                    .find_map(|src| find_secret_read_with_defaults(src, depth + 1))
            });
            if hit.is_some() {
                return hit;
            }
        }
        return None;
    }
    for run in reruns(cmd, launches) {
        let hit = match run {
            Rerun::Script(script) => find_secret_read_with_defaults(&script, depth + 1),
            Rerun::Program(text) => inline::named_read(&text),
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
    let hit = match base.as_bytes() {
        b"xargs" => feeds::xargs_input(operands, input, s, segs, depth),
        b"git" | b"git.exe" => scan_git_config(operands, &cmd.assigns, depth, SECRET),
        _ => None,
    };
    if hit.is_some() {
        return hit;
    }
    if let Some(hit) = feeds::request_item(cmd) {
        return Some(hit);
    }
    // a file a sed script or an awk program reads (`programs`)
    if let Some(read) = programs::program(base, operands).and_then(|p| {
        p.effects
            .reads
            .into_iter()
            .find(|r| names_secret_operand(r))
    }) {
        return Some(read);
    }
    if listed(&NON_READING, base) {
        return None;
    }
    let exempt = name_only(base, operands);
    let operand = operands.iter().enumerate().find_map(|(k, o)| {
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
    });
    // a file an interpreter's inline or piped program names (`inline`), after the operand upstream reads whole
    operand.or_else(|| {
        let words = operands.iter().map(|o| o.text.to_string());
        inline::is_interpreter(base)
            .then(|| {
                words
                    .chain(feeds::input_texts(input, s, segs))
                    .find_map(|text| inline::named_read(&text))
            })
            .flatten()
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
