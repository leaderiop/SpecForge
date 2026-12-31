//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`ansiCBraceClose`, `ansiCBraceCloseBefore`, `bracePatternOp`, `quotedBraceOpen`, `dqElement`, `doubleQuoteEnd`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #5255: under a dollar-quoting reading (`ansi_c::each_shell`) a `${…}` is read as that shell reads
//! it, past its quotes, spans and substitutions, inside "…" too, so `echo "${x:-"'"}"; cat $'.env'` ends the `${…}`
//! where the shell does and the read after it is seen. Where the shell's grammar outruns the reader (a `#` comment
//! or a `case` pattern's `)` in a `$( )` in a `${…}`), the scan is run again with the reader off
//! (`Reading::as_before`), and nothing that scan finds is allowed.

use super::ansi_c::{self, Shell};
use super::shell::{MAX_SPAN_DEPTH, Stop, find, reading, stop, sub};
use super::spans::{backtick_body, backtick_end, paren_close, substitutions};
use super::zsh_math;

/// Whether the `${…}` whose text starts at `i` removes a pattern: its name, then `#` or `%` (`${x#…}`; `${#x}` is a
/// length). dash removes a line continuation before it reads any of it.
fn pattern_op(s: &[char], i: usize) -> bool {
    let skip = |mut p: usize| {
        while s.get(p) == Some(&'\\') && s.get(p + 1) == Some(&'\n') {
            p += 2;
        }
        p
    };
    let next = |mut p: usize, ok: fn(&char) -> bool| {
        while s.get(p).is_some_and(ok) {
            p = skip(p + 1);
        }
        p
    };
    let start = skip(i);
    let end = match s.get(start) {
        Some(c) if c.is_ascii_alphabetic() || *c == '_' => {
            next(start, |c| c.is_ascii_alphanumeric() || *c == '_')
        }
        Some(c) if c.is_ascii_digit() => next(start, char::is_ascii_digit),
        Some(c) if "@*#?$!-".contains(*c) => skip(start + 1),
        _ => return false,
    };
    matches!(s.get(end), Some('#' | '%'))
}

/// The index of the `{` of a `${` at `i` inside "…": bash and dash remove a line continuation first, so
/// `"$\<newline>{x}"` is `"${x}"`; zsh keeps it as text there.
fn quoted_brace_open(s: &[char], i: usize, shell: Shell) -> Option<usize> {
    if s.get(i + 1) == Some(&'{') {
        return Some(i + 1);
    }
    let run = ansi_c::dollar_run(s, i);
    (shell != Shell::Zsh && run.dollars == 1 && s.get(run.end) == Some(&'{')).then_some(run.end)
}

/// Charges the characters a reader passed since `read`, as the arithmetic readers do: false once the readers' budget
/// is spent, the scan stopped. Every reader that runs under a reading charges by distance, so one that calls another
/// on a `${` or `$(` that never closes, and reads on past it, cannot outrun the budget (upstream's `chargeReader`).
pub(super) fn charged(read: &mut usize, i: usize) -> bool {
    let ok = zsh_math::charge((i + 1).saturating_sub(*read));
    *read = i + 1;
    ok
}

/// The index of the `}` closing a `${` opened just before `i` under `shell`'s reading, or `None` when none does
/// (upstream's `ansiCBraceClose`). `in_dq` for a `${…}` inside "…": a `'` there is a quote to bash, to dash only after
/// a pattern operator, and text to zsh. The commands of each `$( )`, `<( )` and backtick span inside go to `nested`.
pub(super) fn close(
    s: &[char],
    mut i: usize,
    shell: Shell,
    mut nested: Option<&mut Vec<String>>,
    in_dq: bool,
    depth: usize,
) -> Option<usize> {
    if reading().as_before {
        return close_before(s, i, shell);
    }
    if depth >= MAX_SPAN_DEPTH {
        stop(Stop::Nested);
        return None;
    }
    let quotes = !in_dq || shell == Shell::Bash || (shell == Shell::Dash && pattern_op(s, i));
    let mut read = i;
    while i < s.len() {
        if !charged(&mut read, i) {
            return None;
        }
        let ch = s[i];
        match ch {
            '}' => return Some(i),
            '\\' => i += 2,
            '`' => {
                let j = backtick_end(s, i + 1)?;
                if let Some(n) = nested.as_deref_mut() {
                    n.push(backtick_body(s, i + 1, j, in_dq));
                }
                i = j + 1;
            }
            '\'' if quotes => i = find(s, '\'', i + 1)? + 1,
            '"' => {
                let j = dq_end(s, i + 1, Some(shell), nested.as_deref_mut(), depth + 1);
                if j >= s.len() {
                    return None;
                }
                i = j + 1;
            }
            '<' | '>' if s.get(i + 1) == Some(&'(') && (!in_dq || shell == Shell::Bash) => {
                i = span(s, i + 2, depth, nested.as_deref_mut())?;
            }
            '$' => {
                let run = ansi_c::dollar_run(s, i);
                let odd = run.dollars % 2 == 1;
                if let Some((open, Some(e))) = zsh_math::bracket(s, i, in_dq) {
                    if let Some(n) = nested.as_deref_mut() {
                        substitutions(&sub(s, open + 1, e), n);
                    }
                    i = e + 1;
                } else if quotes && run.opens_ansi_c(s, shell) {
                    i = ansi_c::quote_end(s, run.end)? + 1;
                } else if odd && s.get(run.end) == Some(&'(') {
                    i = span(s, run.end + 1, depth, nested.as_deref_mut())?;
                } else if (odd || (shell == Shell::Zsh && !in_dq)) && s.get(run.end) == Some(&'{') {
                    i = close(
                        s,
                        run.end + 1,
                        shell,
                        nested.as_deref_mut(),
                        in_dq,
                        depth + 1,
                    )? + 1;
                } else {
                    // a quote or `$"…"` after the run: the branches above read it
                    i = run.end;
                }
            }
            _ => i += 1,
        }
    }
    zsh_math::charge(s.len().saturating_sub(read));
    None
}

/// A `$( )` or `<( )` whose body starts at `i` inside a `${…}`: its command goes to `nested`; where reading resumes,
/// or `None` when it never closes.
fn span(s: &[char], i: usize, depth: usize, nested: Option<&mut Vec<String>>) -> Option<usize> {
    let e = paren_close(s, i, depth + 1);
    if e >= s.len() {
        return None;
    }
    if let Some(n) = nested {
        n.push(sub(s, i, e));
    }
    Some(e + 1)
}

/// The simple end of a `${…}`, with the reader off (upstream's `ansiCBraceCloseBefore`): it skips only `$'…'` spans,
/// and a span that never closes ends at the next `}`.
fn close_before(s: &[char], mut i: usize, shell: Shell) -> Option<usize> {
    while i < s.len() && s[i] != '}' {
        if s[i] != '$' {
            i += 1;
            continue;
        }
        let run = ansi_c::dollar_run(s, i);
        if !run.opens_ansi_c(s, shell) {
            i = run.end;
            continue;
        }
        match ansi_c::quote_end(s, run.end) {
            Some(end) => i = end + 1,
            None => return find(s, '}', i),
        }
    }
    (i < s.len()).then_some(i)
}

/// One element of a "…" at `i` (upstream's `dqElement`): where reading resumes and the text it adds to the word. Under
/// a reading a run of `$` pairs left to right and a `${…}` is read whole (`close`); `in_tag` for a heredoc tag, which
/// is not expanded. With `keep_on_close`, a `${…}`'s commands go to `nested` only when it closes.
pub(super) fn dq_element(
    s: &[char],
    mut i: usize,
    shell: Option<Shell>,
    in_tag: bool,
    mut nested: Option<&mut Vec<String>>,
    keep_on_close: bool,
    depth: usize,
) -> (usize, String) {
    let c = s[i];
    if c == '\\' && s.get(i + 1).is_some_and(|n| "\"\\$`\n".contains(*n)) {
        let text = if s[i + 1] == '\n' {
            String::new()
        } else {
            s[i + 1].to_string()
        };
        return (i + 2, text);
    }
    let mut text = String::new();
    if c == '$'
        && shell.is_some()
        && let Some((pids, next)) = ansi_c::quoted_run(s, i)
    {
        text.extend(std::iter::repeat_n('$', pids));
        i = next;
        if s.get(i) != Some(&'$') {
            return (i, text);
        }
    }
    if s[i] == '$'
        && let Some((open, end)) = zsh_math::bracket(s, i, true)
    {
        if let (Some(e), Some(n)) = (end, nested.as_deref_mut()) {
            substitutions(&sub(s, open + 1, e), n);
        }
        let next = end.map_or(open, |e| e + 1);
        return (next, text + &sub(s, i, next));
    }
    let brace = shell
        .filter(|_| !reading().as_before && !in_tag && s[i] == '$')
        .and_then(|sh| Some((sh, quoted_brace_open(s, i, sh)?)));
    if let Some((sh, open)) = brace {
        let mut inner = Vec::new();
        let into = if keep_on_close {
            Some(&mut inner)
        } else {
            nested.as_deref_mut()
        };
        if let Some(j) = close(s, open + 1, sh, into, true, depth) {
            if let Some(n) = nested.as_deref_mut() {
                n.append(&mut inner);
            }
            return (j + 1, text + &sub(s, i, j + 1));
        }
    }
    if s[i] == '$' && s.get(i + 1) == Some(&'(') {
        let e = paren_close(s, i + 2, depth);
        if let Some(n) = nested {
            let inner = sub(s, i + 2, e);
            // `"$(( `cat \".env\"` ))"`: dash and zsh read the backtick as inside the quotes (#6433)
            if inner.starts_with('(') && inner.contains('`') && inner.contains("\\\"") {
                n.push(inner.replace("\\\"", "\""));
            }
            n.push(inner);
        }
        return (e + 1, text);
    }
    if s[i] == '`' {
        let e = backtick_end(s, i + 1).unwrap_or(s.len());
        if let Some(n) = nested {
            n.push(backtick_body(s, i + 1, e, true));
        }
        return (e + 1, text);
    }
    text.push(s[i]);
    (i + 1, text)
}

/// The index of the `"` closing a "…" whose text starts at `i`, or the length, read as `dq_element` reads it.
pub(super) fn dq_end(
    s: &[char],
    mut i: usize,
    shell: Option<Shell>,
    mut nested: Option<&mut Vec<String>>,
    depth: usize,
) -> usize {
    let mut read = i;
    while i < s.len() && s[i] != '"' {
        if shell.is_some() && !charged(&mut read, i) {
            return s.len();
        }
        i = dq_element(s, i, shell, false, nested.as_deref_mut(), false, depth).0;
    }
    if shell.is_some() {
        charged(&mut read, i.min(s.len()));
    }
    i.min(s.len())
}
