//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`tokenize` and its heredoc and substitution readers), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A shell command line as tokens: words, separators, redirection operators and heredoc bodies, each with the index
//! of the simple command (`seg`) it belongs to, and the command substitutions found inside it.

use std::cell::Cell;

use super::ansi_c::{self, Shell};
use super::group::Head;
use super::heredoc::{self, Tag};
use super::names;
use super::param_reader;
use super::rereaders::{Unread, hold};
use super::spans::{backtick_end, brace_close, paren_close, push_backtick, substitutions};
use super::zsh_math;

/// Which reading of a heredoc the scan makes (#5513), and of dollar-quoting (gsd-core v1.24.0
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
    /// The `${…}` reader is off (gsd-core v1.24.0 #5255, upstream's `asBefore`): a `${…}` ends at its first `}` (past
    /// a `$'…'` span under a reading), and inside "…" it is text. The scan is run so too, because where the shell's
    /// grammar outruns the reader it can end a `${…}` later than the shell (`param_reader`).
    pub as_before: bool,
    /// A `{` or `}` where a heredoc tag is due is the tag, and a `${` there is its text to dash and the plain reading,
    /// since a tag is not expanded (gsd-core v1.24.0 #5255); false is the earlier reading, where the brace is a group
    /// and the `${` an expansion. A command that met such a tag (`heredoc::brace_tag_read`) is scanned that way too.
    pub brace_tags: bool,
}

impl Reading {
    pub const DEFAULT: Self = Self {
        bodies_skipped_in_spans: true,
        tags_as_words: true,
        shell: None,
        orphan_bodies: true,
        as_before: false,
        brace_tags: true,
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
/// rescan tokenizes again, so 600 KB of heredoc bodies ran past the 5000 ms budget. A real command reads a few
/// thousand; the reach gsd-core v1.24.0 documents, a 30,000-character case-block script read from a heredoc and a
/// 3,000-character one inside `$( )`, needs 520,836 and 317,760.
pub(super) const MAX_SCAN_TOKENS: usize = 1 << 19;

/// Why a scan stopped before it read the whole command; the guard denies the command under that name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    /// A span nested deeper than `MAX_SPAN_DEPTH`.
    Nested,
    /// More than `MAX_SCAN_TOKENS` tokens read.
    Complex,
    /// A word whose `${…}` defaults expand past what `params` reads (gsd-core v1.24.0 #6132).
    Variants,
    /// zsh arithmetic openers, or `${…}` expansions, spans and quotes read under a reading (`param_reader`), that take
    /// more than `zsh_math::MAX_MATH_STEPS` characters to read.
    Arithmetic,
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
        zsh_math::set_steps(Some(0)),
        heredoc::set_brace_tag(false),
        names::set_expanded(Some(0)),
    );
    let out = f();
    names::set_expanded(outer.5);
    heredoc::set_brace_tag(outer.4);
    zsh_math::set_steps(outer.3);
    heredoc::set_queued(outer.2);
    let why = STOP.replace(outer.0);
    #[cfg(test)]
    LAST_SCANNED.set(SCANNED.get().unwrap_or_default());
    SCANNED.set(outer.1);
    (out, why)
}

/// Runs `f` inside `judged` with no tokens counted: the debugger-spawn check, which reads the line again after the
/// secret scan, has no token budget of its own. The readers' character budget (`zsh_math::charge`) still holds.
pub(super) fn untallied<T>(f: impl FnOnce() -> T) -> T {
    let outer = SCANNED.replace(None);
    let out = f();
    SCANNED.set(outer);
    out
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

/// A token's text: a separator's is the static string it is, so the many separators of a long line own no copy.
#[derive(Clone)]
pub(super) enum Text {
    Static(&'static str),
    Own(String),
}

impl std::ops::Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Text::Static(text) => text,
            Text::Own(text) => text,
        }
    }
}

impl Text {
    pub(super) fn as_str(&self) -> &str {
        self
    }
}

impl std::fmt::Debug for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), f)
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<str> for Text {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Text::Own(text)
    }
}

impl From<&'static str> for Text {
    fn from(text: &'static str) -> Self {
        Text::Static(text)
    }
}

#[derive(Debug, Clone)]
pub(super) struct Token {
    pub kind: Kind,
    pub text: Text,
    /// A heredoc's tag was quoted: its body is not expanded.
    pub quoted: bool,
    pub seg: usize,
    /// An operator that reads its target (`<`, `0<`), as opposed to writing it.
    pub read: bool,
    /// A descriptor duplication (`2>&1`), which names no file.
    pub dup: bool,
    /// A process substitution's inner command (`<(…)`).
    pub procsub: Option<String>,
    /// How many `env -S` strings the word was split out of (`command::resolve`); 0 for a word of the line.
    pub split: usize,
    /// The word holds an unquoted, unescaped `{`: bash and zsh may expand it as a brace list or a letter range.
    pub braces: bool,
}

fn token(kind: Kind, text: impl Into<Text>, seg: usize) -> Token {
    Token {
        kind,
        text: text.into(),
        quoted: false,
        seg,
        read: false,
        dup: false,
        procsub: None,
        split: 0,
        braces: false,
    }
}

impl AsRef<str> for Token {
    fn as_ref(&self) -> &str {
        &self.text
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

struct Lexer {
    tokens: Vec<Token>,
    nested: Vec<String>,
    buf: String,
    quoted: bool,
    /// An unquoted `{` was read into the word (`Token::braces`).
    braced: bool,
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
            t.braces = self.braced;
            self.tokens.push(t);
        }
        self.buf.clear();
        self.quoted = false;
        self.braced = false;
        self.has_word = false;
    }

    /// A substitution `s[a..b]` in a heredoc tag is part of the tag, taken literally; it is sliced only while a tag is
    /// expected, as upstream does.
    fn literal_in_tag(&mut self, s: &[char], a: usize, b: usize) {
        if self.in_tag() {
            self.buf += &sub(s, a, b);
        }
    }

    fn in_tag(&self) -> bool {
        self.expect_tag.is_some() && reading().tags_as_words
    }

    fn sep(&mut self, text: &'static str) {
        self.flush();
        self.tokens.push(token(Kind::Sep, text, self.seg));
        self.seg += 1;
    }

    /// Whether a lone `ch` (`{` or `}`) opens or closes a group (gsd-core v1.24.0 #6438): only where a command may
    /// start, or for a `}` inside an open group; anywhere else it is an ordinary word (`cat { .env` runs cat on `{` and
    /// `.env`). Where a heredoc tag is due it is the tag (`<<}`), and a group under the earlier tag reading.
    fn brace_is_group(&mut self, ch: char) -> bool {
        if self.expect_tag.is_some() {
            let r = reading();
            if r.tags_as_words && r.brace_tags {
                heredoc::note_brace_tag();
                return false;
            }
            return true;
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
        if let Some(next) = self.arithmetic(s, i, false) {
            return Some(next);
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

    /// zsh's `$[ … ]` after the run of `$` at `i` (`zsh_math::bracket`): the run and the arithmetic are text of the
    /// word, the spans inside are read. Returns where reading resumes.
    fn arithmetic(&mut self, s: &[char], i: usize, in_dq: bool) -> Option<usize> {
        let (open, end) = zsh_math::bracket(s, i, in_dq)?;
        if let Some(e) = end {
            substitutions(&sub(s, open + 1, e), &mut self.nested);
        }
        let next = end.map_or(open, |e| e + 1);
        self.has_word = true;
        self.buf += &sub(s, i, next);
        Some(next)
    }
}

/// Tokenizes `src`: the tokens in order, and the bodies of the command substitutions to scan on their own.
pub(super) fn tokenize(src: &str) -> (Vec<Token>, Vec<String>) {
    // each nested script is tokenized again, so an ASCII one is widened byte by byte, with no UTF-8 decoding
    let s: Vec<char> = if src.is_ascii() {
        src.bytes().map(char::from).collect()
    } else {
        src.chars().collect()
    };
    let mut lx = Lexer {
        tokens: Vec::new(),
        nested: Vec::new(),
        buf: String::new(),
        quoted: false,
        braced: false,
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
        // zsh's `(( … ))` holding a quote, where a word may start
        if ch == '('
            && !lx.has_word
            && let Some(end) = zsh_math::double_paren(&s, i + 1)
        {
            substitutions(&sub(&s, i + 2, end - 1), &mut lx.nested);
            i = end + 1;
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
                let in_tag = lx.expect_tag.is_some();
                while i < s.len() && s[i] != '"' {
                    let (next, text) = param_reader::dq_element(
                        &s,
                        i,
                        shell,
                        in_tag,
                        Some(&mut lx.nested),
                        true,
                        0,
                    );
                    lx.buf += &text;
                    i = next;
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
                let body = sub(&s, i + 2, e);
                // the tag's text is `$(`, the body already sliced and the `)`: slicing the span again copied it twice
                if lx.in_tag() {
                    lx.buf += "$(";
                    lx.buf += &body;
                    lx.buf.extend(s.get(e));
                }
                lx.nested.push(body);
                // a heredoc opened in a span of a tag word waits for nothing: the word is taken literally
                if lx.expect_tag.is_some() {
                    heredoc::forget_since(0);
                }
                i = e + 1;
            }
            '$' if at(i + 1) == Some('{') => {
                lx.has_word = true;
                // a tag is not expanded, so dash ends one at the next metacharacter whatever follows (`<<${;cat .env`)
                let r = reading();
                if lx.expect_tag.is_some()
                    && r.tags_as_words
                    && r.brace_tags
                    && !matches!(shell, Some(Shell::Bash | Shell::Zsh))
                {
                    heredoc::note_brace_tag();
                    lx.buf += "${";
                    i += 2;
                    continue;
                }
                let e = match shell {
                    // under a reading the `${…}` ends where that shell ends it; one no reading closes ends at its
                    // first `}`, so a read after it is seen (`echo ${x:-\}; cat $'.e\x6ev'`)
                    Some(sh) => {
                        let mut inner = Vec::new();
                        let j = param_reader::close(&s, i + 2, sh, Some(&mut inner), false, 0);
                        if j.is_some() {
                            lx.nested.append(&mut inner);
                        }
                        j.or_else(|| find(&s, '}', i).filter(|_| !reading().as_before))
                            .unwrap_or(s.len().saturating_sub(1))
                    }
                    None if reading().as_before => {
                        find(&s, '}', i).unwrap_or(s.len().saturating_sub(1))
                    }
                    None => brace_close(&s, i + 2, 0, &mut lx.nested),
                };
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
                    // read-write: it opens its target for reading, as `<` does
                    ("<>", 2),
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
                lx.sep(if ch == '(' { "(" } else { ")" });
                i += 1;
            }
            '{' | '}'
                if !lx.has_word
                    && at(i + 1).is_none_or(|n| n.is_whitespace() || ";&|)".contains(n))
                    && lx.brace_is_group(ch) =>
            {
                lx.sep(if ch == '{' { "{" } else { "}" });
                i += 1;
            }
            _ => {
                lx.has_word = true;
                lx.braced |= ch == '{';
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
