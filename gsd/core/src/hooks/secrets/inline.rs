//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the interpreter one-liner gap its header documents), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A program an interpreter runs from its words or its input: `python -c`, `node -e`/`-p`, `perl -e`/`-E`, `ruby -e`,
//! `php -r`, `deno eval`, `bun -e`, and a program piped or fed in. Upstream judges such a word as one path, so `python
//! -c "open('.env')"` reads nothing it can see. Here each piece of the text between quotes, brackets, separators and
//! operators is a name, read as written and with the escapes of the languages' plain strings decoded, and a piece that
//! names a secret is a read of it. A name the program builds as it runs (`'.' + 'env'`) is not seen, as upstream
//! documents; a script file the interpreter runs is a file operand, judged as one.

use super::debugger::is_debugger;
use super::names::{last_segment, names_secret_operand};

/// Whether `base` is an interpreter whose program text may name a file: python, pypy, node, deno, bun, perl, ruby or
/// php, with a version suffix (`python3.12`, `perl5.34`) or `.exe`.
pub(super) fn is_interpreter(base: &str) -> bool {
    let base = base.strip_suffix(".exe").unwrap_or(base);
    let family = base.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    INTERPRETERS
        .iter()
        .any(|i| i.len() == family.len() && family.eq_ignore_ascii_case(i))
}

/// The interpreters `is_interpreter` names, in any ASCII case.
const INTERPRETERS: [&str; 10] = [
    "python", "pythonw", "pypy", "node", "nodejs", "deno", "bun", "perl", "ruby", "php",
];

/// The first secret a piece of `text` names, as written or decoded.
pub(super) fn named_read(text: &str) -> Option<String> {
    pieces(text)
        .into_iter()
        .flat_map(|piece| decodings(&piece))
        .find(|name| names_secret_operand(name))
}

/// The debugger a program starts: a `claude` piece (any path to it), then an `--agent` piece and a debugger piece
/// right after it, each as written or decoded (`os.system('claude --agent gsd-debugger')`, `subprocess.run(['claude',
/// '--agent', 'gsd-debugger'])`, `--agent=gsd-debugger`, as `=` ends a piece).
pub(super) fn named_spawn(text: &str) -> Option<String> {
    let pieces: Vec<Vec<String>> = pieces(text).iter().map(|p| decodings(p)).collect();
    let claude = pieces.iter().position(|d| {
        d.iter()
            .any(|p| matches!(last_segment(p), "claude" | "claude.exe"))
    })?;
    pieces[claude..].windows(2).find_map(|pair| {
        pair[0]
            .iter()
            .any(|p| p == "--agent")
            .then(|| pair[1].iter().find(|p| is_debugger(p)).cloned())
            .flatten()
    })
}

/// The characters that end a piece: blanks, quotes, brackets and the operators and separators of the languages. `/`,
/// `.`, `-`, `_` and `\` (an escape) stay inside it.
fn ends_piece(c: char) -> bool {
    c.is_whitespace() || "'\"`()[]{}<>,;=+|&!*?$@#%^~:".contains(c)
}

/// The pieces of `text`, each escape (`\x{…}`, `\u{…}`, `\N{…}` with its braces) kept whole in its piece.
fn pieces(text: &str) -> Vec<String> {
    let cs: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut piece = String::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '\\' && i + 1 < cs.len() {
            let braced = matches!(cs[i + 1], 'x' | 'u' | 'N') && cs.get(i + 2) == Some(&'{');
            let end = if braced {
                cs[i + 2..]
                    .iter()
                    .position(|&c| c == '}')
                    .map_or(i + 2, |k| i + 2 + k + 1)
            } else {
                i + 2
            };
            piece.extend(&cs[i..end]);
            i = end;
        } else if ends_piece(c) {
            if !piece.is_empty() {
                out.push(std::mem::take(&mut piece));
            }
            i += 1;
        } else {
            piece.push(c);
            i += 1;
        }
    }
    if !piece.is_empty() {
        out.push(piece);
    }
    out
}

/// A piece as written and as each language's plain string decodes it: `\xHH` and perl's `\x{…}`, octal `\ooo`,
/// `\uHHHH`, `\u{…}`, `\UHHHHHHHH`, python's `\N{NAME}` and perl's `\N{U+HH}`, and the one-letter escapes; an unknown
/// escape `\c` read as `c` (JavaScript, perl, ruby, php) or kept whole (python).
fn decodings(piece: &str) -> Vec<String> {
    let mut out = vec![piece.to_string()];
    if !piece.contains('\\') {
        return out;
    }
    let cs: Vec<char> = piece.chars().collect();
    let (mut dropped, mut kept) = (String::new(), String::new());
    let mut i = 0;
    while i < cs.len() {
        if cs[i] != '\\' || i + 1 == cs.len() {
            dropped.push(cs[i]);
            kept.push(cs[i]);
            i += 1;
            continue;
        }
        let e = cs[i + 1];
        i += 2;
        let hex = |i: &mut usize, most: usize| -> Option<char> {
            let digits: String = cs[*i..]
                .iter()
                .take(most)
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            *i += digits.len();
            u32::from_str_radix(&digits, 16)
                .ok()
                .and_then(char::from_u32)
        };
        let braced = |i: &mut usize| -> Option<String> {
            if cs.get(*i) != Some(&'{') {
                return None;
            }
            let close = cs[*i..].iter().position(|&c| c == '}')?;
            let inner: String = cs[*i + 1..*i + close].iter().collect();
            *i += close + 1;
            Some(inner)
        };
        let known = match e {
            '\\' | '\'' | '"' | '`' | '/' | '$' => Some(e),
            'a' => Some('\x07'),
            'b' => Some('\x08'),
            'e' => Some('\x1b'),
            'f' => Some('\x0c'),
            'n' => Some('\n'),
            'r' => Some('\r'),
            't' => Some('\t'),
            'v' => Some('\x0b'),
            '0'..='7' => {
                let digits: String = std::iter::once(e)
                    .chain(
                        cs[i..]
                            .iter()
                            .copied()
                            .take(2)
                            .take_while(|c| ('0'..='7').contains(c)),
                    )
                    .collect();
                i += digits.len() - 1;
                u32::from_str_radix(&digits, 8)
                    .ok()
                    .and_then(char::from_u32)
            }
            'x' => match braced(&mut i) {
                Some(inner) => u32::from_str_radix(&inner, 16)
                    .ok()
                    .and_then(char::from_u32),
                None => hex(&mut i, 2),
            },
            'u' => match braced(&mut i) {
                Some(inner) => u32::from_str_radix(&inner, 16)
                    .ok()
                    .and_then(char::from_u32),
                None => hex(&mut i, 4),
            },
            'U' => hex(&mut i, 8),
            'N' => braced(&mut i).map(|name| named_char(&name)),
            _ => None,
        };
        match known {
            Some(c) => {
                dropped.push(c);
                kept.push(c);
            }
            None => {
                dropped.push(e);
                kept.push('\\');
                kept.push(e);
            }
        }
    }
    for decoded in [dropped, kept] {
        if !out.contains(&decoded) {
            out.push(decoded);
        }
    }
    out
}

/// The character a `\N{…}` names: perl's `U+HH`, and the Unicode names a file name is spelled with (`FULL STOP`,
/// `SOLIDUS`, `LATIN SMALL LETTER E`, `DIGIT ONE`); any other name stands for a letter no secret's name holds.
fn named_char(name: &str) -> char {
    let name = name.trim().to_ascii_uppercase();
    if let Some(code) = name.strip_prefix("U+") {
        return u32::from_str_radix(code, 16)
            .ok()
            .and_then(char::from_u32)
            .unwrap_or('\u{fffd}');
    }
    let letter = |rest: &str| rest.len() == 1 && rest.as_bytes()[0].is_ascii_alphabetic();
    match name.as_str() {
        "FULL STOP" | "PERIOD" => '.',
        "SOLIDUS" | "SLASH" => '/',
        "REVERSE SOLIDUS" | "BACKSLASH" => '\\',
        "HYPHEN-MINUS" => '-',
        "LOW LINE" => '_',
        _ => {
            if let Some(rest) = name
                .strip_prefix("LATIN SMALL LETTER ")
                .filter(|r| letter(r))
            {
                return rest
                    .to_ascii_lowercase()
                    .chars()
                    .next()
                    .unwrap_or('\u{fffd}');
            }
            if let Some(rest) = name
                .strip_prefix("LATIN CAPITAL LETTER ")
                .filter(|r| letter(r))
            {
                return rest.chars().next().unwrap_or('\u{fffd}');
            }
            const DIGITS: [&str; 10] = [
                "ZERO", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE",
            ];
            name.strip_prefix("DIGIT ")
                .and_then(|d| DIGITS.iter().position(|&w| w == d))
                .and_then(|d| char::from_digit(d as u32, 10))
                .unwrap_or('\u{fffd}')
        }
    }
}
