//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`findParenClose`, `backtickEnd`, `backtickBody` and the substitution readers), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The readers of a span inside a command line: where a `$( )`, a `${ }` or a backtick span ends, and the commands
//! its body runs, which the scan reads on their own.

use super::ansi_c::{self, Shell};
use super::heredoc;
use super::param_reader;
use super::shell::{MAX_SPAN_DEPTH, Stop, find, reading, stop, sub};
use super::zsh_math;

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
pub(super) fn backtick_body(s: &[char], a: usize, b: usize, in_dq: bool) -> String {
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
pub(super) fn push_backtick(nested: &mut Vec<String>, s: &[char], a: usize, b: usize) {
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
    // zsh's `$(( … ))` holding a quote is arithmetic
    if i >= 2
        && s[i - 2] == '$'
        && let Some(end) = zsh_math::double_paren(s, i)
    {
        return end;
    }
    let mut parens = 1;
    let mut tags: Vec<heredoc::SpanTag> = Vec::new();
    let (shell, orphans) = (reading().shell, reading().orphan_bodies);
    // this span's own heredocs in the queue
    let mut own = 0;
    let mut read = i;
    while i < s.len() {
        if shell.is_some() && !param_reader::charged(&mut read, i) {
            return s.len();
        }
        let ch = s[i];
        if ch == '\\' {
            i += 2;
        } else if let Some(next) = (ch == '$').then(|| zsh_math::skip(s, i, false)).flatten() {
            // zsh lexes a span's body as it lexes the line, arithmetic included (`[zsh-arithmetic-in-span]`)
            i = next;
        } else if let Some(next) = shell
            .filter(|_| ch == '$' && !reading().as_before)
            .and_then(|sh| brace_in_span(s, i, sh, depth))
        {
            i = next;
        } else if let Some(next) = shell
            .filter(|_| ch == '$')
            .and_then(|sh| ansi_c::skip_in_span(s, i, sh))
        {
            i = next;
        } else if ch == '\'' {
            i = find(s, '\'', i + 1).map_or(s.len(), |j| j + 1);
        } else if ch == '"' {
            i = param_reader::dq_end(s, i + 1, shell, None, depth + 1) + 1;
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
    if shell.is_some() {
        param_reader::charged(&mut read, s.len().saturating_sub(1));
    }
    s.len()
}

/// Inside a `$( )` span under `shell`'s reading, past a `${…}` after the run of `$` at `i`, paired as the reading pairs
/// a run: a `(` or `)` in it is text. `None` when the run opens none, or it never closes.
fn brace_in_span(s: &[char], i: usize, shell: Shell, depth: usize) -> Option<usize> {
    let run = ansi_c::dollar_run(s, i);
    let opens = !run.at_quote
        && (run.dollars % 2 == 1 || shell == Shell::Zsh)
        && s.get(run.end) == Some(&'{');
    opens
        .then(|| param_reader::close(s, run.end + 1, shell, None, false, depth + 1))
        .flatten()
        .map(|j| j + 1)
}

/// The index of the `}` that closes a `${` whose body starts at `i` under the plain reading, or the length; `depth`
/// spans enclose it. The `$( )` and backtick bodies inside go to `nested`: upstream jumped to the next `}` and read
/// none of them, so `${x:-$(cat .env)}` ran unread. A `$'…'` span is text there and a run of `$` pairs left to right,
/// as bash reads them: `${x:-$'\'$(cat .env)\''}` and `${x:-$$(cat .env)}` run nothing (bash 5.3, zsh 5.9).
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
    while i < s.len() {
        if s[i] == '$'
            && let Some((open, end)) = zsh_math::bracket(s, i, quoted)
        {
            if let Some(e) = end {
                substitutions(&sub(s, open + 1, e), nested);
            }
            i = end.map_or(open, |e| e + 1);
            continue;
        }
        let run = ansi_c::dollar_run(s, i);
        match (s[i], s.get(i + 1)) {
            ('\\', _) => i += 1,
            // a `}` or a span inside a `$'…'` span is text
            ('$', _) if run.opens_ansi_c(s, Shell::Bash) => {
                let quote = ansi_c::dollar_run(s, i).end;
                match ansi_c::quote_end(s, quote) {
                    Some(end) => i = end,
                    None => return s.len(),
                }
            }
            // the PIDs of a run: only an odd run's last `$` can open a `$(` or `${`
            ('$', _) if run.dollars > 1 && !run.at_quote => {
                i = if run.dollars % 2 == 1 {
                    run.last
                } else {
                    run.end
                };
                continue;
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

/// The `$(…)` and backtick bodies of an unquoted heredoc body, or of zsh's arithmetic.
pub(super) fn substitutions(body: &str, nested: &mut Vec<String>) {
    let s: Vec<char> = body.chars().collect();
    let (mut i, waiting) = (0, heredoc::waiting_len());
    // under a dollar-quoting reading a backslash escapes the next character and a run of `$` pairs left to right:
    // `$$( ' $(cat .env) ' )` is the PID, text and a `$(cat .env)` (upstream's `collectSubstitutions`)
    let paired = reading().shell.is_some();
    while i < s.len() {
        if paired && s[i] == '\\' {
            i += 2;
        } else if let Some((_, next)) = (paired && s[i] == '$')
            .then(|| ansi_c::quoted_run(&s, i))
            .flatten()
        {
            i = next;
        } else if s[i] == '$' && s.get(i + 1) == Some(&'(') {
            let e = paren_close(&s, i + 2, 0);
            nested.push(sub(&s, i + 2, e));
            // a heredoc a body's span opens is the body's, read when it is scanned
            heredoc::forget_since(waiting);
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
