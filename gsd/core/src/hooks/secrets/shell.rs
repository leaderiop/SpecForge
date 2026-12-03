//! Ported from gsd-core v1.19.0 hooks/gsd-secret-read-guard.js (`tokenize` and its heredoc and substitution readers), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A shell command line as tokens: words, separators, redirection operators and heredoc bodies, each with the index
//! of the simple command (`seg`) it belongs to, and the command substitutions found inside it.

use std::cell::Cell;

use super::ansi_c::{self, Shell};
use super::group::Head;
use super::heredoc::{self, Tag};
use super::rereaders::{Unread, hold};

/// Which reading of a heredoc the scan makes (gsd-core v1.19.0, #5513), and of dollar-quoting (gsd-core v1.24.0
/// #5255). A command is scanned under every reading it can read differently in and denied if any finds a read, so a
/// change of reading can add a denial, never remove one.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    /// bash 5 skips the bodies of heredocs opened inside `$( )` when it looks for the closing `)`; bash 3.2 (macOS
    /// `/bin/bash`) does not, so a `)` on a body line closes the substitution.
    pub bodies_skipped_in_spans: bool,
    /// An unquoted tag is a bash word (a CR and a substitution belong to it); false is the earlier reading, where
    /// the tag stopped at any whitespace and at `(`.
    pub tags_as_words: bool,
    /// The shell whose dollar-quoting and `$` runs are read (`ansi_c::each_shell`); `None` reads them as before
    /// #5255: `$` a literal before a plain quote, and a run not paired.
    pub shell: Option<Shell>,
    /// A heredoc a `$( )` left waiting when it closed on its line takes its body from the next newline (gsd-core
    /// v1.24.0 #5515, `heredoc::wait`); false is the earlier reading, where the span's own list dropped it.
    pub orphan_bodies: bool,
}

impl Reading {
    pub const DEFAULT: Self = Self {
        bodies_skipped_in_spans: true,
        tags_as_words: true,
        shell: None,
        orphan_bodies: true,
    };
}

// shortcut: one thread-local reading, as upstream's module flags; thread it as a parameter if the scan ever runs on
// more than one thread.
thread_local!(static READING: Cell<Reading> = const { Cell::new(Reading::DEFAULT) });

pub(super) fn reading() -> Reading {
    READING.with(Cell::get)
}

/// Runs `f` under reading `r`, and restores the reading before it even if `f` panics.
pub(super) fn with_reading<T>(r: Reading, f: impl FnOnce() -> T) -> T {
    struct Restore(Reading);
    impl Drop for Restore {
        fn drop(&mut self) {
            READING.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(READING.with(|c| c.replace(r)));
    f()
}

/// Runs `f` with dollar-quoting read as `shell` reads it, the heredoc reading kept.
pub(super) fn with_shell<T>(shell: Option<Shell>, f: impl FnOnce() -> T) -> T {
    with_reading(Reading { shell, ..reading() }, f)
}

/// How many `$( )` spans the reader follows one inside another. Unbounded, the guest stack overflowed at about 2500,
/// and the guard's failure policy (allow) let the command through; real commands nest fewer than 10.
pub(super) const MAX_SPAN_DEPTH: usize = 128;

/// How many tokens one call's scan reads across all its rescans (nested scripts, heredoc bodies) and readings. Each
/// rescan tokenizes again, so 600 KB of heredoc bodies ran past the 5000 ms budget. A call at the limit takes under
/// 1 s end to end (0.65-0.83 s measured); a real command reads a few thousand.
pub(super) const MAX_SCAN_TOKENS: usize = 1 << 18;

/// Why a scan stopped before it read the whole command; the guard denies the command under that name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    /// A span nested deeper than `MAX_SPAN_DEPTH`.
    Nested,
    /// More than `MAX_SCAN_TOKENS` tokens read.
    Complex,
    /// A word whose `${…}` defaults expand past what `params` reads (gsd-core v1.24.0 #6132).
    Variants,
}

thread_local! {
    static STOP: Cell<Option<Stop>> = const { Cell::new(None) };
    /// The tokens read so far inside `judged`; `None` outside it, where nothing is counted or stopped.
    static SCANNED: Cell<Option<usize>> = const { Cell::new(None) };
}

pub(super) fn stop(why: Stop) {
    if SCANNED.get().is_some() && STOP.get().is_none() {
        STOP.set(Some(why));
    }
}

/// Whether the scan has stopped: what is left of it is not read.
pub(super) fn stopped() -> bool {
    STOP.with(Cell::get).is_some()
}

/// Runs the scan `f` from a zero work count, and says why it stopped, if it did.
pub(super) fn judged<T>(f: impl FnOnce() -> T) -> (T, Option<Stop>) {
    let outer = (
        STOP.replace(None),
        SCANNED.replace(Some(0)),
        heredoc::set_queued(false),
    );
    let out = f();
    heredoc::set_queued(outer.2);
    let why = STOP.replace(outer.0);
    #[cfg(test)]
    LAST_SCANNED.set(SCANNED.get().unwrap_or_default());
    SCANNED.set(outer.1);
    (out, why)
}

#[cfg(test)]
thread_local! {
    /// The tokens the last `judged` scan on this thread read: a test bounds the guard's work by it.
    pub(super) static LAST_SCANNED: Cell<usize> = const { Cell::new(0) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Word,
    Sep,
    Op,
    Heredoc,
}

#[derive(Debug, Clone)]
pub(super) struct Token {
    pub kind: Kind,
    pub text: String,
    /// A heredoc's tag was quoted: its body is not expanded.
    pub quoted: bool,
    pub seg: usize,
    /// An operator that reads its target (`<`, `0<`), as opposed to writing it.
    pub read: bool,
    /// A descriptor duplication (`2>&1`), which names no file.
    pub dup: bool,
    /// A process substitution's inner command (`<(…)`).
    pub procsub: Option<String>,
    /// How many `env -S` strings the word was split out of (`scan::resolve`); 0 for a word of the line.
    pub split: usize,
}

fn token(kind: Kind, text: String, seg: usize) -> Token {
    Token {
        kind,
        text,
        quoted: false,
        seg,
        read: false,
        dup: false,
        procsub: None,
        split: 0,
    }
}

impl Token {
    /// A word an `env -S` string nested `split` deep splits into, in segment `seg`.
    pub(super) fn split_word(text: String, seg: usize, split: usize) -> Self {
        Self {
            split,
            ..token(Kind::Word, text, seg)
        }
    }
}

pub(super) fn find(s: &[char], c: char, from: usize) -> Option<usize> {
    (from..s.len()).find(|&i| s[i] == c)
}

pub(super) fn sub(s: &[char], a: usize, b: usize) -> String {
    s[a.min(s.len())..b.clamp(a.min(s.len()), s.len())]
        .iter()
        .collect()
}

/// The end of a backtick span whose body starts at `i`: the first backtick no backslash escapes. Inside backticks a
/// backslash escapes the next character, so a nested pair is written \`…\` (gsd-core v1.24.0 #6136, `backtickEnd`).
pub(super) fn backtick_end(s: &[char], mut i: usize) -> Option<usize> {
    while i < s.len() {
        match s[i] {
            '\\' => i += 2,
            '`' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// The script a backtick span in `s[a..b]` runs: `\\`, `\`` and `\$` lose their backslash (#6136, `backtickBody`), and
/// so does `\"` when the span is inside double quotes (#6433: ``echo "`cat \".env\"`"`` runs `cat ".env"`).
fn backtick_body(s: &[char], a: usize, b: usize, in_dq: bool) -> String {
    let body = &s[a.min(s.len())..b.clamp(a.min(s.len()), s.len())];
    let escaped = if in_dq { "\\`$\"" } else { "\\`$" };
    let mut out = String::with_capacity(body.len());
    let mut k = 0;
    while let Some(&c) = body.get(k) {
        if c == '\\' && body.get(k + 1).is_some_and(|n| escaped.contains(*n)) {
            k += 1;
        }
        out.extend(body.get(k));
        k += 1;
    }
    out
}

/// A backtick span `s[a..b]` read where it is not known to be inside double quotes: its script read both ways, dash
/// reading a heredoc body's span as quoted and bash not (#6433).
fn push_backtick(nested: &mut Vec<String>, s: &[char], a: usize, b: usize) {
    let (plain, quoted) = (backtick_body(s, a, b, false), backtick_body(s, a, b, true));
    let differs = quoted != plain;
    nested.push(plain);
    if differs {
        nested.push(quoted);
    }
}

/// The index of the `)` that closes a `$(` whose body starts at `i`, or the length; `depth` spans enclose it.
pub(super) fn paren_close(s: &[char], mut i: usize, depth: usize) -> usize {
    if depth >= MAX_SPAN_DEPTH {
        stop(Stop::Nested);
        return s.len();
    }
    let mut parens = 1;
    let mut tags: Vec<heredoc::SpanTag> = Vec::new();
    let (shell, orphans) = (reading().shell, reading().orphan_bodies);
    // this span's own heredocs in the queue
    let mut own = 0;
    while i < s.len() {
        let ch = s[i];
        if ch == '\\' {
            i += 2;
        } else if let Some(next) = shell
            .filter(|_| ch == '$')
            .and_then(|sh| ansi_c::skip_in_span(s, i, sh))
        {
            i = next;
        } else if ch == '\'' {
            i = find(s, '\'', i + 1).map_or(s.len(), |j| j + 1);
        } else if ch == '"' {
            i += 1;
            while i < s.len() && s[i] != '"' {
                if s[i] == '\\' {
                    i += 2;
                } else if s[i] == '$' && s.get(i + 1) == Some(&'(') {
                    i = paren_close(s, i + 2, depth + 1) + 1;
                } else if s[i] == '`' {
                    i = backtick_end(s, i + 1).map_or(s.len(), |j| j + 1);
                } else {
                    i += 1;
                }
            }
            i += 1;
        } else if ch == '`' {
            i = backtick_end(s, i + 1).map_or(s.len(), |j| j + 1);
        } else if ch == '<'
            && reading().bodies_skipped_in_spans
            && s.get(i + 1) == Some(&'<')
            && s.get(i + 2) != Some(&'<')
        {
            let tag = heredoc::read_tag(s, i + 2, depth);
            i = tag.0.end;
            if orphans {
                heredoc::wait(tag);
                own += 1;
            } else {
                tags.push(tag);
            }
        } else if ch == '\n' && orphans && heredoc::waiting_len() > 0 {
            // an earlier span's heredoc read here is one the span-local list dropped: the earlier reading must run
            let waiting = heredoc::take_waiting();
            if waiting.len() > own {
                heredoc::note_queued();
            }
            own = 0;
            i = heredoc::bodies(s, i + 1, &heredoc::sliced(s, waiting)).1;
        } else if ch == '\n' && !tags.is_empty() {
            let tags = heredoc::sliced(s, std::mem::take(&mut tags));
            i = heredoc::bodies(s, i + 1, &tags).1;
        } else {
            if ch == '(' {
                parens += 1;
            } else if ch == ')' {
                parens -= 1;
                if parens == 0 {
                    return i;
                }
            }
            i += 1;
        }
    }
    s.len()
}

/// The index of the `}` that closes a `${` whose body starts at `i`, or the length; `depth` spans enclose it. The
/// `$( )` and backtick bodies inside go to `nested`: upstream jumped to the next `}` and read none of them, so
/// `${x:-$(cat .env)}` ran unread.
pub(super) fn brace_close(
    s: &[char],
    mut i: usize,
    depth: usize,
    nested: &mut Vec<String>,
) -> usize {
    if depth >= MAX_SPAN_DEPTH {
        stop(Stop::Nested);
        return s.len();
    }
    let mut quoted = false;
    let shell = reading().shell;
    while i < s.len() {
        let opens = |sh: Shell| {
            (!quoted || sh == Shell::Bash) && ansi_c::dollar_run(s, i).opens_ansi_c(s, sh)
        };
        match (s[i], s.get(i + 1)) {
            ('\\', _) => i += 1,
            // a `}` inside a `$'…'` span does not close the expansion
            ('$', _) if shell.is_some_and(opens) => {
                let quote = ansi_c::dollar_run(s, i).end;
                match ansi_c::quote_end(s, quote) {
                    Some(end) => i = end,
                    None => return s.len(),
                }
            }
            ('\'', _) if !quoted => i = find(s, '\'', i + 1).unwrap_or(s.len()),
            ('"', _) => quoted = !quoted,
            ('$', Some('(')) => {
                let e = paren_close(s, i + 2, depth + 1);
                nested.push(sub(s, i + 2, e));
                i = e;
            }
            ('$', Some('{')) => i = brace_close(s, i + 2, depth + 1, nested),
            ('`', _) => {
                let e = backtick_end(s, i + 1).unwrap_or(s.len());
                nested.push(backtick_body(s, i + 1, e, quoted));
                i = e;
            }
            ('}', _) if !quoted => return i,
            _ => {}
        }
        i += 1;
    }
    s.len()
}

/// The `$(…)` and backtick bodies of an unquoted heredoc body.
fn substitutions(body: &str, nested: &mut Vec<String>) {
    let s: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < s.len() {
        if s[i] == '$' && s.get(i + 1) == Some(&'(') {
            let e = paren_close(&s, i + 2, 0);
            nested.push(sub(&s, i + 2, e));
            // a heredoc a body's span opens is the body's, read when it is scanned
            heredoc::forget_since(0);
            i = e + 1;
        } else if s[i] == '`' {
            let e = backtick_end(&s, i + 1).unwrap_or(s.len());
            push_backtick(nested, &s, i + 1, e);
            i = e + 1;
        } else {
            i += 1;
        }
    }
}

struct Lexer {
    tokens: Vec<Token>,
    nested: Vec<String>,
    buf: String,
    quoted: bool,
    has_word: bool,
    seg: usize,
    heredocs: Vec<Tag>,
    expect_tag: Option<bool>,
    /// The groups open (`{` read as a group) and the segment's command word, for the lone brace (#6438).
    groups: usize,
    head: Head,
}

impl Lexer {
    fn flush(&mut self) {
        if !self.has_word {
            return;
        }
        if let Some(strip_tabs) = self.expect_tag.take() {
            self.heredocs.push(Tag {
                tag: std::mem::take(&mut self.buf),
                quoted: self.quoted,
                strip_tabs,
                seg: self.seg,
                end: 0,
                orphan: false,
            });
        } else {
            // zsh keeps a `\0` escape's NUL in the word and hands a command the word cut there
            if reading().shell == Some(Shell::Zsh)
                && let Some(nul) = self.buf.find('\0')
            {
                self.buf.truncate(nul);
            }
            let mut t = token(Kind::Word, std::mem::take(&mut self.buf), self.seg);
            t.quoted = self.quoted;
            self.tokens.push(t);
        }
        self.buf.clear();
        self.quoted = false;
        self.has_word = false;
    }

    /// A substitution `s[a..b]` in a heredoc tag is part of the tag, taken literally; it is sliced only while a tag is
    /// expected, as upstream does.
    fn literal_in_tag(&mut self, s: &[char], a: usize, b: usize) {
        if self.expect_tag.is_some() && reading().tags_as_words {
            self.buf += &sub(s, a, b);
        }
    }

    fn sep(&mut self, text: &str) {
        self.flush();
        self.tokens.push(token(Kind::Sep, text.into(), self.seg));
        self.seg += 1;
    }

    /// Whether a lone `ch` (`{` or `}`) opens or closes a group (gsd-core v1.24.0 #6438): only where a command may
    /// start, or for a `}` inside an open group; anywhere else it is an ordinary word (`cat { .env` runs cat on `{` and
    /// `.env`). Where a heredoc tag is due it is the tag (`<<}`), and a group under the earlier tag reading.
    fn brace_is_group(&mut self, ch: char) -> bool {
        if self.expect_tag.is_some() {
            return !reading().tags_as_words;
        }
        let group =
            (ch == '}' && self.groups > 0) || self.head.starts_group(&self.tokens, self.seg);
        if group && ch == '{' {
            self.groups += 1;
        } else if group {
            self.groups = self.groups.saturating_sub(1);
        }
        group
    }

    /// Takes the heredocs closed spans left waiting: the next newline reads their bodies, ahead of any opened later.
    fn adopt_waiting(&mut self, s: &[char]) {
        let waiting = heredoc::sliced(s, heredoc::take_waiting());
        heredoc::note_queued();
        let seg = self.seg;
        self.heredocs.extend(waiting.into_iter().map(|t| Tag {
            seg,
            orphan: true,
            ..t
        }));
    }

    /// Reads the bodies of `tags` from `i` into heredoc tokens; the index after the last one read.
    fn read_bodies(&mut self, s: &[char], i: usize, tags: &[Tag]) -> usize {
        let (bodies, end) = heredoc::bodies(s, i, tags);
        for (body, quoted, seg) in bodies {
            if !quoted {
                substitutions(&body, &mut self.nested);
            }
            let mut t = token(Kind::Heredoc, body, seg);
            t.quoted = quoted;
            self.tokens.push(t);
        }
        end
    }

    /// A run of `$` at `i` under `shell`'s reading (gsd-core v1.24.0 #5255): a `$'…'` span is its decoded value, and
    /// one that never closes or does not decode is held unread; a run before a plain quote or `$"` leaves the quote to
    /// the quote branches; any other run pairs as the shell pairs it, bash and dash leaving `{` or `(` after an even
    /// one literal. Returns where reading resumes, or `None` for a lone `$` the other branches read.
    fn dollar_run(&mut self, s: &[char], i: usize, shell: Shell) -> Option<usize> {
        let run = ansi_c::dollar_run(s, i);
        let dollars = |n: usize| std::iter::repeat_n('$', n);
        if run.at_quote {
            // the `$` that owns the quote is dropped; a heredoc tag is not expanded, so there the opener takes one
            let opens = run.opens_ansi_c(s, shell);
            let opener = run.owns_quote(s, shell) || (self.expect_tag.is_some() && opens);
            let literal = run.dollars - usize::from(opener);
            if literal > 0 {
                self.has_word = true;
                self.buf.extend(dollars(literal));
            }
            if !opens {
                return Some(run.end);
            }
            self.has_word = true;
            self.quoted = true;
            // a span bash reads as a plain quote after a PID (an even run, zsh's reading) never lacks a value
            let Some(end) = ansi_c::quote_end(s, run.end) else {
                if run.owned {
                    hold(Unread::Unterminated);
                }
                return Some(s.len());
            };
            match ansi_c::decode(&sub(s, run.end + 1, end), shell) {
                Some(bytes) => self.buf += &String::from_utf8_lossy(&bytes),
                None if run.owned => hold(Unread::Undecodable),
                None => {}
            }
            return Some(end + 1);
        }
        if run.dollars < 2 {
            return None;
        }
        self.has_word = true;
        // zsh opens a `${` or `$(` after any run: its last `$` goes to those branches
        let odd = run.dollars % 2 == 1 || shell == Shell::Zsh;
        self.buf.extend(dollars(run.dollars - usize::from(odd)));
        Some(if odd { run.last } else { run.end })
    }
}

/// Tokenizes `src`: the tokens in order, and the bodies of the command substitutions to scan on their own.
pub(super) fn tokenize(src: &str) -> (Vec<Token>, Vec<String>) {
    let s: Vec<char> = src.chars().collect();
    let mut lx = Lexer {
        tokens: Vec::new(),
        nested: Vec::new(),
        buf: String::new(),
        quoted: false,
        has_word: false,
        seg: 0,
        heredocs: Vec::new(),
        expect_tag: None,
        groups: 0,
        head: Head::default(),
    };
    heredoc::forget_since(0);
    let at = |i: usize| s.get(i).copied();
    let starts = |i: usize, p: &str| p.chars().enumerate().all(|(k, c)| at(i + k) == Some(c));
    let mut i = 0;
    let shell = reading().shell;
    while i < s.len() {
        if heredoc::waiting_len() > 0 {
            lx.adopt_waiting(&s);
        }
        let ch = s[i];
        if ch == '$'
            && let Some(sh) = shell
            && let Some(next) = lx.dollar_run(&s, i, sh)
        {
            i = next;
            continue;
        }
        match ch {
            '\'' => {
                lx.has_word = true;
                lx.quoted = true;
                let end = find(&s, '\'', i + 1).unwrap_or(s.len());
                lx.buf += &sub(&s, i + 1, end);
                i = end + 1;
            }
            '"' => {
                lx.has_word = true;
                lx.quoted = true;
                i += 1;
                while i < s.len() && s[i] != '"' {
                    let c = s[i];
                    if c == '\\' && at(i + 1).is_some_and(|n| "\"\\$`\n".contains(n)) {
                        if s[i + 1] != '\n' {
                            lx.buf.push(s[i + 1]);
                        }
                        i += 2;
                    } else if c == '$' && at(i + 1) == Some('(') {
                        let e = paren_close(&s, i + 2, 0);
                        let inner = sub(&s, i + 2, e);
                        // `"$(( `cat \".env\"` ))"`: dash and zsh read the backtick as inside the quotes (#6433)
                        if inner.starts_with('(') && inner.contains('`') && inner.contains("\\\"") {
                            lx.nested.push(inner.replace("\\\"", "\""));
                        }
                        lx.nested.push(inner);
                        i = e + 1;
                    } else if c == '`' {
                        let e = backtick_end(&s, i + 1).unwrap_or(s.len());
                        lx.nested.push(backtick_body(&s, i + 1, e, true));
                        i = e + 1;
                    } else {
                        lx.buf.push(c);
                        i += 1;
                    }
                }
                i += 1;
            }
            '\\' => {
                if at(i + 1) == Some('\n') {
                    i += 2;
                    // bash reads a waiting heredoc's body from the next input line even after a continuation, and the
                    // word goes on after the body (#5515)
                    if lx.heredocs.iter().any(|t| t.orphan) {
                        let (orphans, own): (Vec<Tag>, Vec<Tag>) = std::mem::take(&mut lx.heredocs)
                            .into_iter()
                            .partition(|t| t.orphan);
                        lx.heredocs = own;
                        i = lx.read_bodies(&s, i, &orphans);
                    }
                    continue;
                }
                lx.has_word = true;
                if let Some(n) = at(i + 1) {
                    lx.buf.push(n);
                }
                i += 2;
            }
            '$' if at(i + 1) == Some('(') => {
                lx.has_word = true;
                let e = paren_close(&s, i + 2, 0);
                lx.nested.push(sub(&s, i + 2, e));
                lx.literal_in_tag(&s, i, e + 1);
                // a heredoc opened in a span of a tag word waits for nothing: the word is taken literally
                if lx.expect_tag.is_some() {
                    heredoc::forget_since(0);
                }
                i = e + 1;
            }
            '$' if at(i + 1) == Some('{') => {
                lx.has_word = true;
                let e = brace_close(&s, i + 2, 0, &mut lx.nested);
                if lx.expect_tag.is_some() {
                    heredoc::forget_since(0);
                }
                lx.buf += &sub(&s, i, e + 1);
                i = e + 1;
            }
            '`' => {
                lx.has_word = true;
                let e = backtick_end(&s, i + 1).unwrap_or(s.len());
                push_backtick(&mut lx.nested, &s, i + 1, e);
                lx.literal_in_tag(&s, i, e + 1);
                i = e + 1;
            }
            '<' | '>' if at(i + 1) == Some('(') => {
                lx.flush();
                let e = paren_close(&s, i + 2, 0);
                let inner = sub(&s, i + 2, e);
                lx.nested.push(inner.clone());
                let mut t = token(Kind::Word, sub(&s, i, e + 1), lx.seg);
                t.procsub = Some(inner);
                lx.tokens.push(t);
                i = e + 1;
            }
            '\n' => {
                lx.sep("\n");
                i += 1;
                if !lx.heredocs.is_empty() {
                    let tags = std::mem::take(&mut lx.heredocs);
                    i = lx.read_bodies(&s, i, &tags);
                }
            }
            // A CR is not a bash metacharacter: inside a heredoc tag it is part of the word (`EOF` + CR).
            '\r' if lx.expect_tag.is_some() && lx.has_word && reading().tags_as_words => {
                lx.buf.push('\r');
                i += 1;
            }
            ' ' | '\t' | '\r' => {
                lx.flush();
                i += 1;
            }
            '#' if !lx.has_word => i = find(&s, '\n', i).unwrap_or(s.len()),
            '<' | '>' | '&' if ch != '&' || at(i + 1) == Some('>') => {
                let mut fd = String::new();
                if lx.has_word
                    && !lx.quoted
                    && !lx.buf.is_empty()
                    && lx.buf.chars().all(|c| c.is_ascii_digit())
                {
                    fd = std::mem::take(&mut lx.buf);
                    lx.has_word = false;
                } else {
                    lx.flush();
                }
                let (text, len) = [
                    ("<<<", 3),
                    ("<<-", 3),
                    ("<<", 2),
                    ("&>>", 3),
                    ("&>", 2),
                    (">>", 2),
                    (">|", 2),
                ]
                .into_iter()
                .find(|(p, _)| starts(i, p))
                .map_or((ch.to_string(), 1), |(p, n)| (p.to_string(), n));
                let mut j = i + len;
                if text == "<<" || text == "<<-" {
                    lx.expect_tag = Some(text == "<<-");
                    i = j;
                    continue;
                }
                let mut text = text;
                let mut dup = false;
                if (text == "<" || text == ">")
                    && at(j) == Some('&')
                    && at(j + 1).is_some_and(|c| c.is_ascii_digit() || c == '-')
                {
                    let mut k = j + 1;
                    while at(k).is_some_and(|c| c.is_ascii_digit() || c == '-') {
                        k += 1;
                    }
                    text += &sub(&s, j, k);
                    j = k;
                    dup = true;
                }
                let mut t = token(Kind::Op, format!("{fd}{text}"), lx.seg);
                t.read = text.starts_with('<') && text != "<<<";
                t.dup = dup;
                lx.tokens.push(t);
                i = j;
            }
            ';' => {
                let two = at(i + 1) == Some(';');
                lx.sep(if two { ";;" } else { ";" });
                i += if two { 2 } else { 1 };
            }
            '|' => {
                let (text, n) = match at(i + 1) {
                    Some('|') => ("||", 2),
                    Some('&') => ("|&", 2),
                    _ => ("|", 1),
                };
                lx.sep(text);
                i += n;
            }
            '&' => {
                let two = at(i + 1) == Some('&');
                lx.sep(if two { "&&" } else { "&" });
                i += if two { 2 } else { 1 };
            }
            '(' | ')' => {
                lx.sep(&ch.to_string());
                i += 1;
            }
            '{' | '}'
                if !lx.has_word
                    && at(i + 1).is_none_or(|n| n.is_whitespace() || ";&|)".contains(n))
                    && lx.brace_is_group(ch) =>
            {
                lx.sep(&ch.to_string());
                i += 1;
            }
            _ => {
                lx.has_word = true;
                lx.buf.push(ch);
                i += 1;
            }
        }
    }
    lx.flush();
    if let Some(n) = SCANNED.get() {
        SCANNED.set(Some(n + lx.tokens.len()));
        if n + lx.tokens.len() > MAX_SCAN_TOKENS {
            stop(Stop::Complex);
        }
    }
    (lx.tokens, lx.nested)
}
