//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`pipeSourceText`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! What `printf` and `echo` print into a pipe, a process substitution or xargs's input. Upstream joins their operands
//! as written (`pipeSourceText`), so `printf '.e%s\n' nv | xargs cat` hid `.env`; ours formats the text. The shells
//! differ only in the backslash escapes they decode, so the text is printed once per dialect below, each checked on
//! bash 5.3, zsh 5.9, dash, ksh93, macOS `/usr/bin/printf` and `/bin/echo`, and GNU coreutils 9 (`gprintf`,
//! `gecho`), and every distinct text is read.

use super::shell::{Stop, stop};

/// The most bytes one reading prints; past it the scan stops as too complex rather than read part of it.
const MAX_PRINTED: usize = 2 * 1024 * 1024;
/// The widest field or precision formatted: a wider one adds padding or zeros, which name no file.
const MAX_FIELD: usize = 4096;

/// How `\0101` is read: `\NNN` (a printf format), `\0NNN` (zsh's `%b`, `echo -e`), either (bash's `%b`, dash's echo).
#[derive(Clone, Copy, PartialEq)]
enum Octal {
    None,
    Plain,
    Zero,
    Both,
}

/// What `\c` does: kept as written, ends all output, or the control character of the next one (ksh's format).
#[derive(Clone, Copy, PartialEq)]
enum EscC {
    Literal,
    Stop,
    Control,
}

/// One printer's backslash escapes: `\a \b \f \n \r \t \v \\` always, the letters in `extra` (of `eE"?'`), an unknown
/// escape kept or its backslash dropped, octal, `\xHH`, `\uHHHH`/`\UHHHHHHHH`, and `\c`.
#[derive(Clone, Copy)]
struct Escapes {
    extra: &'static str,
    drop_unknown: bool,
    octal: Octal,
    hex: bool,
    c: EscC,
}

const fn esc(extra: &'static str, drop_unknown: bool, octal: Octal, hex: bool, c: EscC) -> Escapes {
    Escapes {
        extra,
        drop_unknown,
        octal,
        hex,
        c,
    }
}

/// Each printf's escapes in its format, then in a `%b` operand: bash, zsh, dash, ksh93, macOS's, GNU's.
const PRINTF: [(Escapes, Escapes); 6] = [
    (
        esc("eE\"?'", false, Octal::Plain, true, EscC::Literal),
        esc("eE", false, Octal::Both, true, EscC::Stop),
    ),
    (
        esc("e", false, Octal::Plain, true, EscC::Stop),
        esc("e", false, Octal::Zero, true, EscC::Stop),
    ),
    (
        esc("", false, Octal::Plain, false, EscC::Literal),
        esc("", false, Octal::Both, false, EscC::Stop),
    ),
    (
        esc("eE\"?'", true, Octal::Plain, true, EscC::Control),
        esc("E", false, Octal::Zero, false, EscC::Stop),
    ),
    (
        esc("\"?'", true, Octal::Plain, false, EscC::Literal),
        esc("", false, Octal::Both, false, EscC::Stop),
    ),
    (
        esc("e\"?'", false, Octal::Plain, true, EscC::Stop),
        esc("e", false, Octal::Both, true, EscC::Stop),
    ),
];

/// Each echo that decodes escapes: macOS's `/bin/echo` (`\c` only), bash's `-e`, zsh's, dash's, ksh93's `-e`, GNU's
/// `-e`. bash's and ksh's echo without `-e` print the text as written.
const ECHO: [Escapes; 6] = [
    esc("", false, Octal::None, false, EscC::Stop),
    esc("eE", false, Octal::Zero, true, EscC::Stop),
    esc("e", false, Octal::Zero, true, EscC::Stop),
    esc("", false, Octal::Both, false, EscC::Stop),
    esc("E", false, Octal::Zero, false, EscC::Stop),
    esc("e", false, Octal::Both, true, EscC::Stop),
];

fn digits(s: &[u8], from: usize, max: usize, radix: u32) -> (u32, usize) {
    let (mut v, mut n) = (0u32, 0);
    while n < max
        && let Some(d) = s.get(from + n).and_then(|&b| char::from(b).to_digit(radix))
    {
        v = v.wrapping_mul(radix).wrapping_add(d);
        n += 1;
    }
    (v, n)
}

/// Decodes the escape at `s[i] == b'\\'` into `out`; the index past it, and whether it ends all output.
fn escape(s: &[u8], i: usize, e: Escapes, out: &mut Vec<u8>) -> (usize, bool) {
    let Some(&c) = s.get(i + 1) else {
        out.push(b'\\');
        return (i + 1, false);
    };
    let single = match c {
        b'a' => Some(7),
        b'b' => Some(8),
        b'f' => Some(12),
        b'n' => Some(10),
        b'r' => Some(13),
        b't' => Some(9),
        b'v' => Some(11),
        b'\\' => Some(b'\\'),
        b'e' | b'E' if e.extra.contains(char::from(c)) => Some(27),
        b'"' | b'?' | b'\'' if e.extra.contains(char::from(c)) => Some(c),
        _ => None,
    };
    if let Some(b) = single {
        out.push(b);
        return (i + 2, false);
    }
    let octal = match (e.octal, c) {
        (Octal::Zero | Octal::Both, b'0') => Some((i + 2, 3)),
        (Octal::Plain, b'0'..=b'7') | (Octal::Both, b'1'..=b'7') => Some((i + 1, 3)),
        _ => None,
    };
    if let Some((from, max)) = octal {
        let (v, n) = digits(s, from, max, 8);
        out.push((v & 0xff) as u8);
        return (from + n, false);
    }
    if e.hex && matches!(c, b'x' | b'u' | b'U') {
        let max = match c {
            b'x' => 2,
            b'u' => 4,
            _ => 8,
        };
        let (v, n) = digits(s, i + 2, max, 16);
        if n > 0 {
            if c == b'x' {
                out.push(v as u8);
            } else {
                let ch = char::from_u32(v).unwrap_or(char::REPLACEMENT_CHARACTER);
                out.extend(ch.to_string().as_bytes());
            }
            return (i + 2 + n, false);
        }
    }
    match (c, e.c) {
        (b'c', EscC::Stop) => return (i + 2, true),
        (b'c', EscC::Control) => {
            let x = s.get(i + 2).copied().unwrap_or(0);
            out.push(x & 0x1f);
            return (i + 3, false);
        }
        _ => {}
    }
    if !e.drop_unknown {
        out.push(b'\\');
    }
    out.push(c);
    (i + 2, false)
}

/// `s` with its escapes decoded, and whether a `\c` ended it.
fn unescape(s: &str, e: Escapes) -> (Vec<u8>, bool) {
    let (s, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while let Some(&b) = s.get(i) {
        if b != b'\\' {
            out.push(b);
            i += 1;
            continue;
        }
        let (next, stops) = escape(s, i, e, &mut out);
        if stops {
            return (out, true);
        }
        i = next;
    }
    (out, false)
}

/// The integer a printf operand gives: C's `strtol` with base 0, or a leading quote's character code.
fn integer(arg: &str) -> i64 {
    let t = arg.trim_start();
    if let Some(rest) = t.strip_prefix(['\'', '"']) {
        return rest.chars().next().map_or(0, |c| i64::from(u32::from(c)));
    }
    let (neg, t) = t
        .strip_prefix('-')
        .map_or((false, t.strip_prefix('+').unwrap_or(t)), |r| (true, r));
    let (radix, body) = if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        (16, h)
    } else if t.starts_with('0') {
        (8, t)
    } else {
        (10, t)
    };
    let v = body
        .chars()
        .map_while(|c| c.to_digit(radix))
        .fold(0i64, |v, d| {
            v.saturating_mul(i64::from(radix))
                .saturating_add(i64::from(d))
        });
    if neg { -v } else { v }
}

/// One conversion's text, before its field is padded.
fn convert(conv: u8, prec: Option<usize>, alt: bool, arg: &str, b: Escapes) -> (Vec<u8>, bool) {
    let cut = |mut v: Vec<u8>| {
        if let Some(p) = prec {
            v.truncate(p);
        }
        v
    };
    let int = |digits: String| match prec {
        Some(p) if p > digits.len() => "0".repeat(p - digits.len()) + &digits,
        _ => digits,
    };
    let text = match conv {
        b's' | b'q' | b'Q' => return (cut(arg.as_bytes().to_vec()), false),
        b'b' => {
            let (v, stops) = unescape(arg, b);
            return (cut(v), stops);
        }
        b'c' => arg.chars().next().map(String::from).unwrap_or_default(),
        b'd' | b'i' => {
            let v = integer(arg);
            (if v < 0 { "-" } else { "" }).to_string() + &int(v.unsigned_abs().to_string())
        }
        b'u' => int((integer(arg) as u64).to_string()),
        b'o' => {
            (if alt { "0" } else { "" }).to_string() + &int(format!("{:o}", integer(arg) as u64))
        }
        b'x' | b'X' => {
            let v = integer(arg) as u64;
            let s = (if alt && v != 0 { "0x" } else { "" }).to_string() + &int(format!("{v:x}"));
            if conv == b'X' { s.to_uppercase() } else { s }
        }
        b'e' | b'E' | b'f' | b'F' | b'g' | b'G' | b'a' | b'A' => {
            let v: f64 = arg.trim().parse().unwrap_or(0.0);
            let p = prec.unwrap_or(6);
            let s = match conv {
                b'e' | b'E' => format!("{v:.p$e}"),
                b'f' | b'F' => format!("{v:.p$}"),
                _ => format!("{v}"),
            };
            if conv.is_ascii_uppercase() {
                s.to_uppercase()
            } else {
                s
            }
        }
        _ => String::new(),
    };
    (text.into_bytes(), false)
}

/// What one printf prints of `format` and `args`, with escapes `(fmt, b)`: the format is reused while it takes
/// operands and some are left; `None` past `MAX_PRINTED`.
fn print(format: &str, args: &[&str], (fe, be): (Escapes, Escapes)) -> Option<Vec<u8>> {
    let f = format.as_bytes();
    let (mut out, mut next) = (Vec::new(), 0);
    let take = |next: &mut usize| {
        *next += 1;
        args.get(*next - 1).copied().unwrap_or("")
    };
    // a field's width or precision: digits, or `*` for the next operand
    let number = |i: &mut usize, next: &mut usize| {
        if f.get(*i) == Some(&b'*') {
            *i += 1;
            return Some(usize::try_from(integer(take(next)).unsigned_abs()).unwrap_or(MAX_FIELD));
        }
        let (v, n) = digits(f, *i, 10, 10);
        *i += n;
        (n > 0).then_some(v as usize)
    };
    loop {
        let first = next;
        let mut i = 0;
        while let Some(&ch) = f.get(i) {
            if out.len() > MAX_PRINTED {
                return None;
            }
            if ch == b'\\' {
                let (to, stops) = escape(f, i, fe, &mut out);
                if stops {
                    return Some(out);
                }
                i = to;
                continue;
            }
            i += 1;
            if ch != b'%' {
                out.push(ch);
                continue;
            }
            if f.get(i) == Some(&b'%') {
                out.push(b'%');
                i += 1;
                continue;
            }
            let start = i;
            while f.get(i).is_some_and(|c| b"-+ #0'".contains(c)) {
                i += 1;
            }
            let (left, alt) = (f[start..i].contains(&b'-'), f[start..i].contains(&b'#'));
            let width = number(&mut i, &mut next).unwrap_or(0).min(MAX_FIELD);
            let prec = if f.get(i) == Some(&b'.') {
                i += 1;
                Some(number(&mut i, &mut next).unwrap_or(0).min(MAX_FIELD))
            } else {
                None
            };
            while f.get(i).is_some_and(|c| b"hlLqjzt".contains(c)) {
                i += 1;
            }
            let Some(&conv) = f.get(i) else { break };
            i += 1;
            if conv == b'(' {
                // bash's and ksh's `%(datefmt)T`: a date, which names no file
                i = f[i..]
                    .windows(2)
                    .position(|w| w == b")T")
                    .map_or(f.len(), |p| i + p + 2);
                take(&mut next);
                continue;
            }
            let (text, stops) = convert(conv, prec, alt, take(&mut next), be);
            let pad = vec![b' '; width.saturating_sub(text.len())];
            if left {
                out.extend(text.iter().chain(&pad));
            } else {
                out.extend(pad.iter().chain(&text));
            }
            if stops {
                return Some(out);
            }
        }
        if next == first || next >= args.len() {
            return Some(out);
        }
    }
}

/// The texts `printf ops…` prints, one per dialect that prints it differently (one when it holds no backslash), or
/// `None` when one passes `MAX_PRINTED`: the scan then stops as too complex. `-v NAME` prints nothing.
pub(super) fn printf(ops: &[&str]) -> Option<Vec<String>> {
    let ops = match ops {
        ["-v", ..] => return Some(vec![String::new()]),
        ["--", rest @ ..] => rest,
        _ => ops,
    };
    let Some((format, args)) = ops.split_first() else {
        return Some(vec![String::new()]);
    };
    let dialects = if ops.iter().any(|o| o.contains('\\')) {
        &PRINTF[..]
    } else {
        &PRINTF[..1]
    };
    let mut texts: Vec<String> = Vec::new();
    for &d in dialects {
        let Some(bytes) = print(format, args, d) else {
            stop(Stop::Complex);
            return None;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if !texts.contains(&text) {
            texts.push(text);
        }
    }
    Some(texts)
}

/// The texts `echo ops…` prints: as written, and as each echo that decodes escapes prints it.
pub(super) fn echo(ops: &[&str]) -> Vec<String> {
    let raw = ops.join(" ");
    let mut texts = vec![raw.clone()];
    if raw.contains('\\') {
        for e in ECHO {
            let text = String::from_utf8_lossy(&unescape(&raw, e).0).into_owned();
            if !texts.contains(&text) {
                texts.push(text);
            }
        }
    }
    texts
}
