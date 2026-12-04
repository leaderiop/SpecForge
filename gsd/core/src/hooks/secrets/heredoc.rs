//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`readHeredocTag`, `consumeHeredocBodies`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The heredocs of a shell line: a tag read inside a `$( )` span, and the bodies tags open. gsd-core v1.24.0 #5515
//! (`orphanHeredocs`): a heredoc opened in a `$( )` or `<( )` that closes before any newline still waits for its
//! body, which bash reads at the next newline of the enclosing input (`echo $(cat <<EOF) x`, then the body lines).
//! The span reader queues it here, and the next newline, in a span or in the tokenizer, takes the whole queue, in
//! textual order, as bash keeps one. Only the default reading queues (`Reading::orphan_bodies`); the others keep the
//! span-local list the guard had before #5515, and a line whose verdict the queue can change is read that way too
//! (`queued`), so the queue only adds denials.

use std::cell::{Cell, RefCell};

use super::ansi_c::{self, Shell};
use super::shell::{find, reading, sub};
use super::spans::{backtick_end, paren_close};

#[derive(Clone)]
pub(super) struct Tag {
    pub tag: String,
    pub quoted: bool,
    pub strip_tabs: bool,
    pub seg: usize,
    pub end: usize,
    /// Opened in a span that closed before the newline (#5515): a line continuation reads its body too.
    pub orphan: bool,
}

/// A tag read in a span, and where its text is in the line; `None` when the tag is already in `Tag::tag`.
pub(super) type SpanTag = (Tag, Option<(usize, usize)>);

thread_local! {
    /// The heredocs spans left waiting, in textual order: the line's own, one tokenize at a time.
    static ORPHANS: RefCell<Vec<SpanTag>> = const { RefCell::new(Vec::new()) };
    /// Whether a heredoc was left waiting by a closed span in the command judged now, so the reading without the queue
    /// runs too.
    static QUEUED: Cell<bool> = const { Cell::new(false) };
    /// Whether a brace or a `${` was read as a heredoc tag's text in the command judged now (`Reading::brace_tags`).
    static BRACE_TAG: Cell<bool> = const { Cell::new(false) };
}

#[cfg(test)]
thread_local! {
    /// The characters of the span tags sliced on this thread: a test bounds the span reader's work by it.
    pub(super) static TAG_CHARS: Cell<usize> = const { Cell::new(0) };
}

/// A heredoc tag in a span, and where its text is in `s`: the text is sliced only when a body line is read, because
/// a tag holds the spans nested in it, and slicing it at every level made a deep nesting quadratic. A tag holding a
/// `$'…'` span under bash's or zsh's reading is its decoded value, already in the tag. A heredoc opened in a span of
/// the tag word waits for nothing: the word is taken literally.
pub(super) fn read_tag(s: &[char], mut i: usize, depth: usize) -> SpanTag {
    let strip_tabs = s.get(i) == Some(&'-');
    if strip_tabs {
        i += 1;
    }
    while matches!(s.get(i), Some(' ' | '\t')) {
        i += 1;
    }
    let r = reading();
    if let Some(shell) = r.shell
        && let Some((tag, end)) = ansi_c::tag_word(s, i, shell, r.tags_as_words)
    {
        let tag = Tag {
            tag,
            quoted: true,
            strip_tabs,
            seg: 0,
            end,
            orphan: false,
        };
        return (tag, None);
    }
    // bash's `<<$"EOF"` is `<<"EOF"`
    if r.shell == Some(Shell::Bash) && s.get(i) == Some(&'$') && s.get(i + 1) == Some(&'"') {
        i += 1;
    }
    let mut quoted = false;
    let text;
    if let Some(&q @ ('\'' | '"')) = s.get(i) {
        let j = find(s, q, i + 1);
        text = (i + 1, j.unwrap_or(s.len()));
        quoted = true;
        i = j.map_or(s.len(), |j| j + 1);
    } else {
        if s.get(i) == Some(&'\\') {
            quoted = true;
            i += 1;
        }
        let start = i;
        let words = r.tags_as_words;
        let waiting = waiting_len();
        while let Some(&c) = s.get(i) {
            // a `matches!`, not a search of a string per character: a tag can hold a megabyte of the line
            let metachar = matches!(c, ';' | '&' | '|' | '<' | '>' | '(' | ')');
            if metachar
                || if words {
                    matches!(c, ' ' | '\t' | '\n')
                } else {
                    c.is_whitespace()
                }
            {
                break;
            }
            // A substitution inside the word belongs to the tag, taken literally (`E$(x)F` waits for `E$(x)F`).
            let end = match (words, c, s.get(i + 1)) {
                (true, '$', Some('(')) => Some(paren_close(s, i + 2, depth + 1)),
                (true, '$', Some('{')) => Some(find(s, '}', i).unwrap_or(s.len() - 1)),
                (true, '`', _) => Some(backtick_end(s, i + 1).unwrap_or(s.len() - 1)),
                _ => None,
            };
            i = end.map_or(i + 1, |e| e + 1);
        }
        forget_since(waiting);
        text = (start, i);
    }
    let tag = Tag {
        tag: String::new(),
        quoted,
        strip_tabs,
        seg: 0,
        end: i,
        orphan: false,
    };
    (tag, Some(text))
}

/// The tags read in a span, their text sliced from `s`.
pub(super) fn sliced(s: &[char], tags: Vec<SpanTag>) -> Vec<Tag> {
    tags.into_iter()
        .map(|(t, text)| match text {
            Some((a, b)) => {
                #[cfg(test)]
                TAG_CHARS.with(|n| n.set(n.get() + b.saturating_sub(a)));
                Tag {
                    tag: sub(s, a, b),
                    ..t
                }
            }
            None => t,
        })
        .collect()
}

/// The bodies of the heredocs `tags` opened, read line by line from `i`; the index after the last one read.
pub(super) fn bodies(
    s: &[char],
    mut i: usize,
    tags: &[Tag],
) -> (Vec<(String, bool, usize)>, usize) {
    let mut bodies = Vec::new();
    for t in tags {
        let (mut body, mut terminated) = (String::new(), false);
        while i < s.len() {
            let nl = find(s, '\n', i);
            let line = sub(s, i, nl.unwrap_or(s.len()));
            i = nl.map_or(s.len(), |n| n + 1);
            let probe = if t.strip_tabs {
                line.trim_start_matches('\t')
            } else {
                &line
            };
            if probe == t.tag {
                terminated = true;
                break;
            }
            body += &line;
            body.push('\n');
        }
        bodies.push((body, t.quoted, t.seg));
        if !terminated {
            break;
        }
    }
    (bodies, i)
}

/// Queues a heredoc a span opened: it waits for the next newline, in the span or after it.
pub(super) fn wait(tag: SpanTag) {
    ORPHANS.with_borrow_mut(|q| q.push(tag));
}

/// How many heredocs wait.
pub(super) fn waiting_len() -> usize {
    ORPHANS.with_borrow(Vec::len)
}

/// Takes every heredoc that waits, the first queued first.
pub(super) fn take_waiting() -> Vec<SpanTag> {
    ORPHANS.with_borrow_mut(std::mem::take)
}

/// Drops the heredocs queued since the queue held `len`: they were opened where nothing waits for them.
pub(super) fn forget_since(len: usize) {
    ORPHANS.with_borrow_mut(|q| q.truncate(len));
}

/// Notes that a span closed with a heredoc still waiting.
pub(super) fn note_queued() {
    QUEUED.set(true);
}

/// Whether a span closed with a heredoc still waiting since `set_queued` last reset it.
pub(super) fn queued() -> bool {
    QUEUED.get()
}

/// Sets whether a heredoc was left waiting, and says what it was.
pub(super) fn set_queued(v: bool) -> bool {
    QUEUED.replace(v)
}

/// Notes that a brace or a `${` was read as a heredoc tag's text.
pub(super) fn note_brace_tag() {
    BRACE_TAG.set(true);
}

/// Whether a brace or a `${` was read as a heredoc tag's text since `set_brace_tag` last reset it.
pub(super) fn brace_tag_read() -> bool {
    BRACE_TAG.get()
}

/// Sets whether a brace tag was read, and says what it was.
pub(super) fn set_brace_tag(v: bool) -> bool {
    BRACE_TAG.replace(v)
}
