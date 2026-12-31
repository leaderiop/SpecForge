//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the tokenizer's quoting), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #5255 and #5264 (`READINGS`, `decodeAnsiC`, `decodeAnsiCBash`, `decodeAnsiCZsh`, `dollarRun`,
//! `opensAnsiC`, `ownsQuote`, `ansiCQuoteEnd`, `ansiCTagWord`, `readsEachWay`): dollar-quoting is read as the shell
//! that runs the line reads it, which a hook cannot see. bash and zsh decode a `$'…'` word, each its own way (zsh is
//! the Bash tool's shell on macOS); dash (`sh` on Debian and Ubuntu) reads the `$` as a literal and the quote as a plain
//! one. A line holding dollar-quoting is scanned under each of the three and then as before (`each_shell`), and any
//! reading's read or spawn is the denial. Both decoders give the bytes bash 5.2.21 and zsh 5.9 gave on the 1200 rows of
//! upstream's `tests/fixtures/ansi-c-decode-oracle.json`.

use super::shell::with_shell;

/// The shell whose reading of dollar-quoting the tokenizer makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shell {
    Bash,
    Zsh,
    Dash,
}

/// bash's single-character escapes, as byte values.
const BASH_ESCAPES: [(u8, u8); 13] = [
    (b'a', 0x07),
    (b'b', 0x08),
    (b'e', 0x1b),
    (b'E', 0x1b),
    (b'f', 0x0c),
    (b'n', 0x0a),
    (b'r', 0x0d),
    (b't', 0x09),
    (b'v', 0x0b),
    (b'\\', 0x5c),
    (b'\'', 0x27),
    (b'"', 0x22),
    (b'?', 0x3f),
];

fn escape(c: u8, table: &[(u8, u8)]) -> Option<u8> {
    table.iter().find(|(k, _)| *k == c).map(|&(_, v)| v)
}

fn hex_digit(b: Option<&u8>) -> Option<u32> {
    b.and_then(|&b| char::from(b).to_digit(16))
}

fn octal_digit(b: Option<&u8>) -> Option<u32> {
    b.and_then(|&b| char::from(b).to_digit(8))
}

/// The bytes `shell` gives the text between `$'` and its closing quote, in a UTF-8 locale, or `None` when it has no
/// value: the text holds a literal NUL (no shell can take it in an argument), or zsh refuses the code point. bash's
/// value ends at its first NUL; zsh's keeps them (the tokenizer cuts a command word there, a heredoc tag keeps it).
/// dash has no dollar-quoting: its text is the raw one.
pub(super) fn decode(raw: &str, shell: Shell) -> Option<Vec<u8>> {
    if raw.contains('\0') {
        return None;
    }
    match shell {
        Shell::Bash => Some(decode_bash(raw.as_bytes())),
        Shell::Zsh => decode_zsh(raw.as_bytes()),
        Shell::Dash => Some(raw.as_bytes().to_vec()),
    }
}

/// bash 5.2's value (`ansicstr`, lib/sh/strtrans.c): the single escapes above, `\nnn` (one to three octal digits),
/// `\xHH`, `\x{H…}` (every hex digit, the low byte kept), `\uHHHH`, `\UHHHHHHHH`, `\cX`; any other escape keeps its
/// backslash. A NUL ends the value.
fn decode_bash(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut k = 0;
    while k < s.len() {
        let c = s[k];
        k += 1;
        if c != b'\\' || k == s.len() {
            out.push(c);
            continue;
        }
        let c = s[k];
        k += 1;
        if let Some(v) = escape(c, &BASH_ESCAPES) {
            out.push(v);
        } else if let Some(d) = octal_digit(Some(&c)) {
            let mut v = d;
            for _ in 0..2 {
                let Some(d) = octal_digit(s.get(k)) else {
                    break;
                };
                v = v * 8 + d;
                k += 1;
            }
            out.push((v & 0xff) as u8);
        } else if c == b'x' && s.get(k) == Some(&b'{') {
            k += 1;
            let mut v = 0;
            while let Some(d) = hex_digit(s.get(k)) {
                v = ((v << 4) | d) & 0xff;
                k += 1;
            }
            if s.get(k) == Some(&b'}') {
                k += 1;
            }
            out.push(v as u8);
        } else if matches!(c, b'x' | b'u' | b'U') {
            let max = match c {
                b'x' => 2,
                b'u' => 4,
                _ => 8,
            };
            let (mut v, mut n) = (0u32, 0);
            while n < max
                && let Some(d) = hex_digit(s.get(k))
            {
                v = v * 16 + d;
                k += 1;
                n += 1;
            }
            match (n, c) {
                (0, _) => out.extend([b'\\', c]),
                (_, b'x') => out.push(v as u8),
                _ => out.extend(bash_code_point_bytes(v)),
            }
        } else if c == b'c' && k < s.len() {
            // `\c\\` is one control character
            let x = s[k];
            k += 1;
            if x == b'\\' && s.get(k) == Some(&b'\\') {
                k += 1;
            }
            out.push(if x == b'?' { 0x7f } else { x & 0x1f });
        } else {
            out.extend([b'\\', c]);
        }
    }
    if let Some(cut) = out.iter().position(|&b| b == 0) {
        out.truncate(cut);
    }
    out
}

/// The bytes bash 5.2 writes for `\u` and `\U`: the UTF-8 pattern extended to every value below 2^31, surrogates and
/// values past U+10FFFF included (`\ud800` is ed a0 80), and nothing at or above 2^31.
fn bash_code_point_bytes(mut v: u32) -> Vec<u8> {
    if v < 0x80 {
        return vec![v as u8];
    }
    if v >= 0x8000_0000 {
        return Vec::new();
    }
    let len = match v {
        0x80..0x800 => 2,
        0x800..0x1_0000 => 3,
        0x1_0000..0x20_0000 => 4,
        0x20_0000..0x400_0000 => 5,
        _ => 6,
    };
    let mut bytes = vec![0u8; len];
    for b in bytes[1..].iter_mut().rev() {
        *b = 0x80 | (v & 0x3f) as u8;
        v >>= 6;
    }
    bytes[0] = ((0xff00u32 >> len) & 0xff) as u8 | v as u8;
    bytes
}

/// zsh's single-character escapes that are not the character itself.
const ZSH_ESCAPES: [(u8, u8); 9] = [
    (b'a', 0x07),
    (b'b', 0x08),
    (b'e', 0x1b),
    (b'E', 0x1b),
    (b'f', 0x0c),
    (b'n', 0x0a),
    (b'r', 0x0d),
    (b't', 0x09),
    (b'v', 0x0b),
];

/// zsh 5.9's value (`getkeystring` with `GETKEYS_DOLLARS_QUOTE`, Src/utils.c), or `None` for a code point zsh cannot
/// encode (a surrogate, or past U+10FFFF). Any other escape drops its backslash; `\x` and an octal escape read a
/// three-byte window that skips blanks and takes a sign, and `\x` with no digit (or `\x{`) is a NUL; `\u`/`\U` with
/// no digit is a NUL; `\M` and `\C` (the dash after them optional) set the meta bit and mask the control bits of the
/// next character written, `\C-?` being DEL.
fn decode_zsh(s: &[u8]) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    // meta 2: `\M` written after `\C`, applied first
    let (mut meta, mut control) = (0u8, false);
    let mut k = 0;
    while k < s.len() {
        let c = s[k];
        k += 1;
        if c != b'\\' || k == s.len() {
            out.push(c);
            modify(&mut out, &mut meta, &mut control);
            continue;
        }
        let e = s[k];
        k += 1;
        if let Some(v) = escape(e, &ZSH_ESCAPES) {
            out.push(v);
            modify(&mut out, &mut meta, &mut control);
        } else if e == b'M' || e == b'C' {
            if s.get(k) == Some(&b'-') {
                k += 1;
            }
            if e == b'M' {
                meta = 1 + u8::from(control);
            } else {
                control = true;
            }
        } else if e == b'u' || e == b'U' {
            let max = if e == b'u' { 4 } else { 8 };
            let (mut v, mut n) = (0u32, 0);
            while n < max
                && let Some(d) = hex_digit(s.get(k))
            {
                v = v * 16 + d;
                k += 1;
                n += 1;
            }
            // "character not in range"; a pending `\M` / `\C` waits for the next character
            let ch = char::from_u32(v)?;
            out.extend(ch.encode_utf8(&mut [0; 4]).bytes());
        } else if octal_digit(Some(&e)).is_some() || e == b'x' {
            let hex = e == b'x';
            let mut p = if hex { k } else { k - 1 };
            let stop = (k + 2).min(s.len());
            while p < stop && matches!(s[p], b' ' | b'\t' | b'\n') {
                p += 1;
            }
            let mut neg = false;
            if p < stop && matches!(s[p], b'-' | b'+') {
                neg = s[p] == b'-';
                p += 1;
            }
            let mut v: i32 = 0;
            while p < stop {
                let d = if hex {
                    hex_digit(s.get(p))
                } else {
                    octal_digit(s.get(p))
                };
                let Some(d) = d else {
                    break;
                };
                v = v * if hex { 16 } else { 8 } + d as i32;
                p += 1;
            }
            k = p;
            out.push((if neg { -v } else { v } & 0xff) as u8);
            modify(&mut out, &mut meta, &mut control);
        } else {
            out.push(e);
            modify(&mut out, &mut meta, &mut control);
        }
    }
    Some(out)
}

/// Applies a pending zsh `\M` / `\C` to the character just written.
fn modify(out: &mut [u8], meta: &mut u8, control: &mut bool) {
    let Some(t) = out.last_mut() else {
        return;
    };
    if *meta == 2 {
        *t |= 0x80;
        *meta = 0;
    }
    if *control {
        *t = if *t == b'?' { 0x7f } else { *t & 0x9f };
        *control = false;
    }
    if *meta == 1 {
        *t |= 0x80;
        *meta = 0;
    }
}

/// A run of `$` (upstream's `dollarRun`): `end` is just past it, `last` its last `$`, `dollars` how many it holds
/// (a `\<newline>` inside it is a line continuation, not a break), `at_quote` whether a quote follows, and `owned`
/// whether a `$` opens that quote: `$$` is the PID and pairs left to right, so only an odd `$` left over owns it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Run {
    pub end: usize,
    pub last: usize,
    pub dollars: usize,
    pub at_quote: bool,
    pub owned: bool,
}

pub(super) fn dollar_run(s: &[char], i: usize) -> Run {
    let (mut end, mut last, mut dollars) = (i, i, 0);
    loop {
        match (s.get(end), s.get(end + 1)) {
            (Some('$'), _) => {
                dollars += 1;
                last = end;
                end += 1;
            }
            (Some('\\'), Some('\n')) => end += 2,
            _ => break,
        }
    }
    let at_quote = matches!(s.get(end), Some('\'' | '"'));
    Run {
        end,
        last,
        dollars,
        at_quote,
        owned: at_quote && dollars % 2 == 1,
    }
}

impl Run {
    /// Whether the run's last `$` belongs to the quote after it: always for `$'…'`, and for `$"…"` only in bash (zsh
    /// keeps the `$`). Never under dash.
    pub(super) fn owns_quote(self, s: &[char], shell: Shell) -> bool {
        shell != Shell::Dash
            && self.owned
            && (s.get(self.end) == Some(&'\'') || shell == Shell::Bash)
    }

    /// Whether the `'` after the run opens a `$'…'` span: bash pairs the run, so only an odd one does; zsh opens one
    /// after any run; dash never does.
    pub(super) fn opens_ansi_c(self, s: &[char], shell: Shell) -> bool {
        s.get(self.end) == Some(&'\'')
            && match shell {
                Shell::Bash => self.owned,
                Shell::Zsh => self.dollars > 0,
                Shell::Dash => false,
            }
    }
}

/// A run of two or more `$` at `i` inside "…" or a heredoc body (upstream's `quotedRun`): bash, zsh and dash all pair
/// it left to right there, so `"$$(x)"` is the PID and `(x)`, and `"$$$(…)"` the PID and a `$(…)`. The PIDs' count,
/// and where reading resumes: past an even run, or on an odd run's last `$`, for the `$(` test after it.
pub(super) fn quoted_run(s: &[char], i: usize) -> Option<(usize, usize)> {
    let run = dollar_run(s, i);
    let odd = run.dollars % 2 == 1;
    (run.dollars >= 2).then(|| {
        (
            run.dollars - usize::from(odd),
            if odd { run.last } else { run.end },
        )
    })
}

/// The index of the `'` closing a `$'…'` span whose opening quote is at `i`, or `None` when it never closes: a
/// backslash escapes the next character, so `\'` and `\\` never close it.
pub(super) fn quote_end(s: &[char], mut i: usize) -> Option<usize> {
    i += 1;
    while i < s.len() && s[i] != '\'' {
        i += if s[i] == '\\' { 2 } else { 1 };
    }
    (i < s.len()).then_some(i)
}

/// Inside a `$( )` span under `shell`'s reading, where reading resumes after the `$` at `i`: past a `$'…'` span (the
/// quote's `'` would otherwise end nowhere it ends), at the quote a run leaves to the plain branches, or at the last
/// `$` of a run, the only one that can open a `$(`. `None` for a lone `$` not before a quote.
pub(super) fn skip_in_span(s: &[char], i: usize, shell: Shell) -> Option<usize> {
    let run = dollar_run(s, i);
    if run.at_quote {
        if run.opens_ansi_c(s, shell) {
            return Some(quote_end(s, run.end).map_or(s.len(), |e| e + 1));
        }
        return Some(run.end);
    }
    (run.last > i).then_some(run.last)
}

/// A heredoc tag word at `i` that holds a `$'…'` span, read whole under `shell` (upstream's `ansiCTagWord`): plain and
/// double quotes, a backslash escape, and the span's value, so `<<$'E\x4fF'` waits for `EOF`. `None` for a word with
/// no span, which the tag reader reads as before. A tag is not expanded, so the opener takes one `$` of its run.
pub(super) fn tag_word(
    s: &[char],
    mut i: usize,
    shell: Shell,
    as_words: bool,
) -> Option<(String, usize)> {
    let ends = |c: char| {
        if as_words {
            " \t\n;&|<>()".contains(c)
        } else {
            c.is_whitespace() || ";&|<>()".contains(c)
        }
    };
    let (mut tag, mut saw_span) = (String::new(), false);
    while let Some(&ch) = s.get(i).filter(|&&c| !ends(c)) {
        match ch {
            '\\' => {
                // `\<newline>` continues the line
                tag.extend(s.get(i + 1).filter(|&&n| n != '\n'));
                i += 2;
            }
            '$' => {
                let run = dollar_run(s, i);
                let opens = run.opens_ansi_c(s, shell);
                let opener = run.owns_quote(s, shell) || opens;
                tag.extend(std::iter::repeat_n('$', run.dollars - usize::from(opener)));
                i = run.end;
                if opens {
                    let end = quote_end(s, i);
                    let raw: String = s[i + 1..end.unwrap_or(s.len())].iter().collect();
                    // an unreadable span is held where the tokenizer meets it
                    match decode(&raw, shell) {
                        Some(bytes) => tag += &String::from_utf8_lossy(&bytes),
                        None => tag += &raw,
                    }
                    saw_span = true;
                    i = end.map_or(s.len(), |e| e + 1);
                }
            }
            '\'' => {
                let j = (i + 1..s.len()).find(|&j| s[j] == '\'').unwrap_or(s.len());
                tag.extend(&s[i + 1..j]);
                i = j + 1;
            }
            '"' => {
                i += 1;
                while let Some(&c) = s.get(i).filter(|&&c| c != '"') {
                    match (c, s.get(i + 1)) {
                        ('\\', Some('\n')) => i += 2,
                        ('\\', Some(&n)) if "\"\\$`".contains(n) => {
                            tag.push(n);
                            i += 2;
                        }
                        _ => {
                            tag.push(c);
                            i += 1;
                        }
                    }
                }
                i += 1;
            }
            _ => {
                tag.push(ch);
                i += 1;
            }
        }
    }
    saw_span.then(|| (tag, i.min(s.len())))
}

/// Whether `command` holds a form the shells read differently: `$'`, `$"`, `$${` or `$$(`, or a quote beside `((` or
/// `$[` (zsh's arithmetic, `zsh_math`), line continuations joined first (bash joins them before it reads a quote).
/// One pass, no copy: each nested script comes back here, so a rescan per form cost every level the whole text again.
pub(super) fn reads_each_way(command: &str) -> bool {
    // bytes: every form is ASCII, and no byte of a longer UTF-8 character is
    let (mut quote, mut math) = (false, false);
    let (mut before, mut last) = (0, 0);
    let mut bs = command.bytes().peekable();
    while let Some(c) = bs.next() {
        if c == b'\\' && bs.peek() == Some(&b'\n') {
            bs.next();
            continue;
        }
        match (before, last, c) {
            (_, b'$', b'\'' | b'"') | (b'$', b'$', b'{' | b'(') => return true,
            (_, b'(', b'(') | (_, b'$', b'[') => math = true,
            _ => {}
        }
        quote |= matches!(c, b'\'' | b'"');
        if quote && math {
            return true;
        }
        (before, last) = (last, c);
    }
    false
}

/// Runs the scan `f` of `command` under bash's, zsh's and dash's readings and then the plain one, until one finds
/// something, when `command` reads differently in them (`reads_each_way`); otherwise under the plain reading alone.
/// Each body a scan reads again comes back through here and picks its own readings.
pub(super) fn each_shell<T>(command: &str, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    if reads_each_way(command) {
        for shell in [Shell::Bash, Shell::Zsh, Shell::Dash] {
            if let Some(hit) = with_shell(Some(shell), &mut f) {
                return Some(hit);
            }
        }
    }
    with_shell(None, f)
}
