//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the search-operand carve-out of `findSecretRead`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! awk's I/O positions, as the POSIX grammar and gawk, mawk and the one true awk (macOS) read a program: `getline <
//! FILE` reads a file, `CMD | getline`, `print | CMD` (and gawk's `|&`) and `system(CMD)` run a shell command, an
//! assignment to `ARGV[i]` names a file the main loop reads, and gawk's `@include FILE` reads one. A string literal in
//! such a position is that file or command; any other expression (a variable, a concatenation) is computed as the
//! program runs, so the guard cannot read it. `ARGC` only says how many `ARGV` entries are read: a raised count reads
//! empty entries or assigned ones, which are judged where they are assigned. `close` and `fflush` open nothing, and
//! `print > FILE` writes.

use super::Effects;

/// How a regex literal is read: gawk and mawk read a bracket expression whole (`/[/]/`), the one true awk may not.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Brackets {
    Whole,
    Ignored,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    /// A string literal's text between its quotes, escapes as written.
    Str(String),
    Num,
    Regex,
    Name(String),
    Op(&'static str),
    Newline,
}

/// The keywords after which a `/` starts a regex: a statement or an operand follows them, never a division.
const KEYWORDS: [&str; 23] = [
    "BEGIN",
    "END",
    "BEGINFILE",
    "ENDFILE",
    "function",
    "func",
    "if",
    "else",
    "while",
    "for",
    "do",
    "break",
    "continue",
    "next",
    "nextfile",
    "exit",
    "return",
    "delete",
    "in",
    "print",
    "printf",
    "switch",
    "case",
];

/// The operators, longer before shorter.
const OPS: [&str; 42] = [
    "**=", "|&", "||", "&&", "==", "!=", "<=", ">=", ">>", "!~", "++", "--", "+=", "-=", "*=",
    "/=", "%=", "^=", "**", "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "|", "!", "~", "?",
    ":", "+", "-", "*", "/", "%", "^", "$", "=",
];

/// What `program` does when an awk reads it with `brackets`; none when that awk rejects it (an unterminated string or
/// regex, an unbalanced bracket), so it runs nothing.
pub(super) fn effects(program: &str, brackets: Brackets) -> Option<Effects> {
    let toks = lex(program, brackets)?;
    let pairs = pairs(&toks)?;
    let enclosing = enclosing(&toks);
    let mut out = Effects::default();
    // where the text a pipe's statement prints starts: after the statement's start or the last pipe
    let mut printed_from = 0;
    for (j, t) in toks.iter().enumerate() {
        let at = |k: usize| toks.get(k);
        if matches!(t, Tok::Newline | Tok::Op(";" | "{" | "}")) {
            printed_from = j + 1;
        }
        match t {
            Tok::Name(n) if n == "getline" => {
                let mut k = j + 1;
                // the variable getline sets: a name, an element, or a field
                match at(k) {
                    Some(Tok::Name(v)) if !KEYWORDS.contains(&v.as_str()) => {
                        k += 1;
                        if at(k) == Some(&Tok::Op("[")) {
                            k = pairs[k]? + 1;
                        }
                    }
                    Some(Tok::Op("$")) => {
                        while at(k) == Some(&Tok::Op("$")) {
                            k += 1;
                        }
                        k = match at(k) {
                            Some(Tok::Op("(")) => pairs[k]? + 1,
                            _ => k + 1,
                        };
                    }
                    _ => {}
                }
                if at(k) == Some(&Tok::Op("<")) {
                    literal(&toks, &pairs, k + 1, &mut out.reads, &mut out.computed);
                }
            }
            Tok::Op("|" | "|&") => {
                if matches!(at(j + 1), Some(Tok::Name(n)) if n == "getline") {
                    let start = expression_start(&toks, &pairs, j);
                    literal_span(&toks, &pairs, start, j, &mut out.runs, &mut out.computed);
                } else {
                    let end = expression_end(&toks, &pairs, j + 1);
                    literal_span(&toks, &pairs, j + 1, end, &mut out.runs, &mut out.computed);
                    // what a statement prints into the pipe: a shell reads it as its script
                    for printed in &toks[printed_from..j] {
                        if let Tok::Str(s) = printed {
                            out.runs.extend(decoded(s));
                        }
                    }
                }
                printed_from = j + 1;
            }
            Tok::Name(n) if n == "system" => match at(j + 1) {
                Some(Tok::Op("(")) => {
                    let close = pairs[j + 1]?;
                    if close > j + 2 {
                        literal_span(
                            &toks,
                            &pairs,
                            j + 2,
                            close,
                            &mut out.runs,
                            &mut out.computed,
                        );
                    }
                }
                _ => out.computed = true,
            },
            Tok::Name(n) if n == "ARGV" => {
                let before = j.checked_sub(1).and_then(&at);
                if at(j + 1) != Some(&Tok::Op("[")) {
                    // the whole array: walked (`in`) or deleted, or handed to a function that may fill it
                    if !matches!(before, Some(Tok::Name(b)) if b == "in" || b == "delete") {
                        out.computed = true;
                    }
                    continue;
                }
                let close = pairs[j + 1]?;
                let mutated = matches!(before, Some(Tok::Op("++" | "--")))
                    || matches!(before, Some(Tok::Name(b)) if b == "getline")
                    || enclosing[j].is_some_and(|open| {
                        matches!(open.checked_sub(1).map(|p| &toks[p]),
                            Some(Tok::Name(f)) if f == "sub" || f == "gsub")
                    });
                match at(close + 1) {
                    Some(Tok::Op("=")) => {
                        literal(&toks, &pairs, close + 2, &mut out.reads, &mut out.computed);
                    }
                    Some(Tok::Op(
                        "+=" | "-=" | "*=" | "/=" | "%=" | "^=" | "**=" | "++" | "--",
                    )) => out.computed = true,
                    _ => out.computed |= mutated,
                }
            }
            Tok::Op("@") => match at(j + 1) {
                Some(Tok::Name(d)) if d == "include" => {
                    literal(&toks, &pairs, j + 2, &mut out.reads, &mut out.computed);
                }
                Some(Tok::Name(d)) if d == "namespace" => {}
                // a typed regex `@/re/`
                Some(Tok::Regex) => {}
                // `@load` an extension, an indirect call `@f()`
                _ => out.computed = true,
            },
            _ => {}
        }
    }
    Some(out)
}

/// The tokens of `program`; none for a string or regex that never closes, or a byte no awk takes.
fn lex(program: &str, brackets: Brackets) -> Option<Vec<Tok>> {
    let b = program.as_bytes();
    let mut toks: Vec<Tok> = Vec::new();
    // each open `(`: whether it opens the condition of `if`, `while`, `for` or `switch`
    let mut parens: Vec<bool> = Vec::new();
    // whether the last `)` closed such a condition
    let mut control_closed = false;
    let mut i = 0;
    while i < b.len() {
        let pushed = toks.len();
        let c = b[i];
        match c {
            b' ' | b'\t' | b'\r' => i += 1,
            b'\\' if matches!(b.get(i + 1), Some(b'\n')) => i += 2,
            b'\\' if b.get(i + 1) == Some(&b'\r') && b.get(i + 2) == Some(&b'\n') => i += 3,
            b'\n' => {
                toks.push(Tok::Newline);
                i += 1;
            }
            b'#' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' => {
                let start = i + 1;
                i = start;
                loop {
                    match *b.get(i)? {
                        b'\\' => i += 2,
                        b'"' => break,
                        b'\n' => return None,
                        _ => i += 1,
                    }
                }
                toks.push(Tok::Str(program.get(start..i)?.to_string()));
                i += 1;
            }
            b'/' if regex_may_start(toks.last(), control_closed) => {
                i += 1;
                loop {
                    match *b.get(i)? {
                        b'\\' => i += 2,
                        b'/' => break,
                        b'\n' => return None,
                        b'[' if brackets == Brackets::Whole => i = bracket_end(b, i + 1)?,
                        _ => i += 1,
                    }
                }
                toks.push(Tok::Regex);
                i += 1;
            }
            c if c.is_ascii_digit()
                || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) =>
            {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.') {
                    let exponent = matches!(b[i], b'e' | b'E');
                    i += 1;
                    if exponent && matches!(b.get(i), Some(b'+' | b'-')) {
                        i += 1;
                    }
                }
                toks.push(Tok::Num);
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                toks.push(Tok::Name(program[start..i].to_string()));
            }
            b'@' => {
                toks.push(Tok::Op("@"));
                i += 1;
            }
            _ => {
                let op = OPS.iter().find(|op| b[i..].starts_with(op.as_bytes()))?;
                match *op {
                    "(" => {
                        let control = matches!(toks.last(), Some(Tok::Name(n))
                            if matches!(n.as_str(), "if" | "while" | "for" | "switch"));
                        parens.push(control);
                    }
                    ")" => control_closed = parens.pop().unwrap_or(false),
                    _ => {}
                }
                toks.push(Tok::Op(op));
                i += op.len();
                continue;
            }
        }
        if toks.len() != pushed {
            control_closed = false;
        }
    }
    Some(toks)
}

/// Whether a `/` after `prev` starts a regex: where an operand may start, and after the `)` of a condition (`if (x)
/// /re/`). After an operand (a name, a number, a string, a regex, `)`, `]`, a postfix `++`) it divides, and after
/// `getline`, which is itself an operand.
fn regex_may_start(prev: Option<&Tok>, control_closed: bool) -> bool {
    match prev {
        None | Some(Tok::Newline) => true,
        Some(Tok::Str(_) | Tok::Num | Tok::Regex) => false,
        Some(Tok::Name(n)) => KEYWORDS.contains(&n.as_str()),
        Some(Tok::Op(")")) => control_closed,
        Some(Tok::Op("]" | "++" | "--")) => false,
        Some(Tok::Op(_)) => true,
    }
}

/// The index after a bracket expression that opened before `i`: a leading `^` and `]`, and `[:…:]`, `[.….]` and
/// `[=…=]` classes up to their own close; none at a newline or the end.
fn bracket_end(b: &[u8], mut i: usize) -> Option<usize> {
    if b.get(i) == Some(&b'^') {
        i += 1;
    }
    if b.get(i) == Some(&b']') {
        i += 1;
    }
    loop {
        match *b.get(i)? {
            b']' => return Some(i + 1),
            b'\n' => return None,
            b'\\' => i += 2,
            b'[' if matches!(b.get(i + 1), Some(b'.' | b':' | b'=')) => {
                let kind = b[i + 1];
                i += 2;
                while !(*b.get(i)? == kind && b.get(i + 1) == Some(&b']')) {
                    i += 1;
                }
                i += 2;
            }
            _ => i += 1,
        }
    }
}

/// Each bracket's partner: `(` with `)`, `[` with `]`, `{` with `}`; none when they do not balance.
fn pairs(toks: &[Tok]) -> Option<Vec<Option<usize>>> {
    let mut out = vec![None; toks.len()];
    let mut open: Vec<(usize, &str)> = Vec::new();
    for (k, t) in toks.iter().enumerate() {
        match t {
            Tok::Op(o @ ("(" | "[" | "{")) => open.push((k, o)),
            Tok::Op(c @ (")" | "]" | "}")) => {
                let (o, kind) = open.pop()?;
                if !matches!((kind, *c), ("(", ")") | ("[", "]") | ("{", "}")) {
                    return None;
                }
                out[o] = Some(k);
                out[k] = Some(o);
            }
            _ => {}
        }
    }
    open.is_empty().then_some(out)
}

/// Whether a token ends an expression: what may follow a whole one.
fn ends_expression(t: Option<&Tok>) -> bool {
    matches!(
        t,
        None | Some(Tok::Newline | Tok::Op(")" | "]" | "}" | ";" | "," | "&&" | "||"))
    )
}

/// The literal at `k` (a string or a number, alone in its expression, in parentheses or not): each of its decodings
/// pushed onto `into`; anything else sets `computed`.
fn literal(
    toks: &[Tok],
    pairs: &[Option<usize>],
    k: usize,
    into: &mut Vec<String>,
    computed: &mut bool,
) {
    let end = match toks.get(k) {
        Some(Tok::Op("(")) => pairs[k].map_or(k, |c| c + 1),
        _ => k + 1,
    };
    if ends_expression(toks.get(end)) {
        literal_span(toks, pairs, k, end, into, computed);
    } else {
        *computed = true;
    }
}

/// The expression `toks[start..end]`, when it is one literal (in parentheses or not): its decodings onto `into`; else
/// `computed`.
fn literal_span(
    toks: &[Tok],
    pairs: &[Option<usize>],
    mut start: usize,
    mut end: usize,
    into: &mut Vec<String>,
    computed: &mut bool,
) {
    while end > start + 1 && toks[start] == Tok::Op("(") && pairs[start] == Some(end - 1) {
        start += 1;
        end -= 1;
    }
    match &toks[start..end] {
        [Tok::Str(s)] => into.extend(decoded(s)),
        [Tok::Num] => {}
        _ => *computed = true,
    }
}

/// Where the expression before the `|` at `j` starts: back over whole bracket pairs to the token after the nearest one
/// that ends an expression or an operator of lower precedence than the pipe.
fn expression_start(toks: &[Tok], pairs: &[Option<usize>], j: usize) -> usize {
    let mut k = j;
    while k > 0 {
        let t = &toks[k - 1];
        if let Tok::Op(")" | "]") = t {
            match pairs[k - 1] {
                Some(open) => {
                    k = open;
                    continue;
                }
                None => break,
            }
        }
        let boundary = match t {
            Tok::Newline => true,
            Tok::Op(o) => matches!(
                *o,
                "{" | "}"
                    | "("
                    | "["
                    | ";"
                    | ","
                    | "="
                    | "+="
                    | "-="
                    | "*="
                    | "/="
                    | "%="
                    | "^="
                    | "**="
                    | "&&"
                    | "||"
                    | "!"
                    | "?"
                    | ":"
                    | "~"
                    | "!~"
                    | "=="
                    | "!="
                    | "<"
                    | "<="
                    | ">"
                    | ">="
                    | ">>"
                    | "|"
                    | "|&"
            ),
            Tok::Name(n) => KEYWORDS.contains(&n.as_str()) || n == "getline",
            _ => false,
        };
        if boundary {
            break;
        }
        k -= 1;
    }
    k
}

/// Where the expression that starts at `k` (a pipe's command) ends: at the end of its statement, a `)` or `]` it does
/// not open, a `,`, or another pipe.
fn expression_end(toks: &[Tok], pairs: &[Option<usize>], mut k: usize) -> usize {
    while let Some(t) = toks.get(k) {
        match t {
            Tok::Op("(" | "[") => k = pairs[k].unwrap_or(k) + 1,
            Tok::Newline | Tok::Op(")" | "]" | "}" | "{" | ";" | "," | "|" | "|&" | ">" | ">>") => {
                break;
            }
            _ => k += 1,
        }
    }
    k
}

/// Each token's innermost enclosing `(`, when no `{` or `[` opens between them: the call or group it is an argument of.
fn enclosing(toks: &[Tok]) -> Vec<Option<usize>> {
    let mut open: Vec<Option<usize>> = Vec::new();
    let mut out = Vec::with_capacity(toks.len());
    for (k, t) in toks.iter().enumerate() {
        if let Tok::Op(")" | "]" | "}") = t {
            open.pop();
        }
        out.push(open.last().copied().flatten());
        match t {
            Tok::Op("(") => open.push(Some(k)),
            Tok::Op("[" | "{") => open.push(None),
            _ => {}
        }
    }
    out
}

/// A string literal's text as each awk decodes it: the escapes `\\`, `\"`, `\/`, `\a` to `\v`, octal `\ooo` and gawk's
/// hex `\xhh`, with an unknown escape `\c` read as `c` (gawk, mawk) or kept whole (the one true awk).
fn decoded(raw: &str) -> Vec<String> {
    let mut variants = vec![String::new(), String::new()];
    let cs: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] != '\\' || i + 1 == cs.len() {
            variants.iter_mut().for_each(|v| v.push(cs[i]));
            i += 1;
            continue;
        }
        let e = cs[i + 1];
        i += 2;
        let known = match e {
            '\\' | '"' | '/' => Some(e),
            'a' => Some('\x07'),
            'b' => Some('\x08'),
            'f' => Some('\x0c'),
            'n' => Some('\n'),
            'r' => Some('\r'),
            't' => Some('\t'),
            'v' => Some('\x0b'),
            '0'..='7' => {
                let mut n = e.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    match cs.get(i).and_then(|d| d.to_digit(8)) {
                        Some(d) => {
                            n = n * 8 + d;
                            i += 1;
                        }
                        None => break,
                    }
                }
                char::from_u32(n)
            }
            'x' if cs.get(i).is_some_and(char::is_ascii_hexdigit) => {
                let mut n = 0;
                for _ in 0..2 {
                    match cs.get(i).and_then(|d| d.to_digit(16)) {
                        Some(d) => {
                            n = n * 16 + d;
                            i += 1;
                        }
                        None => break,
                    }
                }
                char::from_u32(n)
            }
            _ => None,
        };
        match known {
            Some(c) => variants.iter_mut().for_each(|v| v.push(c)),
            None => {
                variants[0].push(e);
                variants[1].push('\\');
                variants[1].push(e);
            }
        }
    }
    if variants[0] == variants[1] {
        variants.pop();
    }
    variants
}
