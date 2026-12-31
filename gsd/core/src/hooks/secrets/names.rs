//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js and hooks/lib/filename-classification.js, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! Which names are secret files (`.env`, `.env.<suffix>`, `.secrets`; not a template), and which Grep globs can select
//! one. A glob is judged per brace alternative, against the names a secret file may take; a shell word's braces are
//! expanded as bash expands them (`expand_operand_word`, gsd-core v1.24.0 #6439's `expandOperandWord`).

use std::cell::Cell;
use std::collections::HashMap;

const NON_SECRET_ENV_SUFFIXES: [&str; 4] = ["example", "sample", "template", "dist"];
pub(super) const MAX_GLOB_ALTERNATIVES: usize = 64;
const GLOB_PROBES: [&str; 10] = [
    ".env",
    ".secrets",
    ".env.local",
    ".env.development",
    ".env.production",
    ".env.staging",
    ".env.test",
    ".env.development.local",
    ".env.production.local",
    ".env.zzq",
];

/// The last path segment, trailing slashes dropped.
pub(super) fn last_segment(tok: &str) -> &str {
    segment(tok, true)
}

/// The last segment, `\` a separator only when `backslash_separates`.
fn segment(tok: &str, backslash_separates: bool) -> &str {
    if !tok
        .bytes()
        .any(|b| b == b'/' || (backslash_separates && b == b'\\'))
    {
        return tok;
    }
    let sep = |c: char| c == '/' || (backslash_separates && c == '\\');
    let s = tok.trim_end_matches(sep);
    s.rsplit(sep).next().unwrap_or(s)
}

/// The text after the last dot, or the whole name when there is none.
fn final_extension(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(_, ext)| ext)
}

/// Windows ignores trailing dots and spaces: `.env.` is `.env`.
fn normalize_windows_basename(name: &str) -> &str {
    name.trim_end_matches(['.', ' '])
}

fn is_secret_basename(name: &str) -> bool {
    let n = normalize_windows_basename(name);
    if n == ".env" || n == ".secrets" {
        return true;
    }
    n.strip_prefix(".env.").is_some_and(|suffix| {
        !suffix.is_empty()
            && !NON_SECRET_ENV_SUFFIXES.contains(&final_extension(suffix).to_lowercase().as_str())
    })
}

/// Whether `tok` names a secret file, alone or as `ref:path`, `\` a path separator (a Read path, a Grep glob).
pub(super) fn names_secret(tok: &str) -> bool {
    names_secret_by(tok, true)
}

fn names_secret_by(tok: &str, backslash_separates: bool) -> bool {
    if !holds_secret_name(tok) {
        return false;
    }
    let lower = tok.to_lowercase();
    if is_secret_basename(segment(&lower, backslash_separates)) {
        return true;
    }
    lower
        .rfind(':')
        .is_some_and(|colon| is_secret_basename(segment(&lower[colon + 1..], backslash_separates)))
}

/// Whether `tok` holds `.env` or `.secrets` in any ASCII case, as every name `names_secret_by` takes for a secret does
/// once lowercased: `to_lowercase` turns no other character into an ASCII dot or letter of either (only `İ` and the
/// Kelvin sign lowercase to ASCII, `i` and `k`), so a word without one is no secret and is not copied.
fn holds_secret_name(tok: &str) -> bool {
    let b = tok.as_bytes();
    b.iter().enumerate().any(|(k, &c)| {
        c == b'.'
            && [&b"env"[..], b"secrets"].iter().any(|name| {
                b[k + 1..]
                    .get(..name.len())
                    .is_some_and(|w| w.eq_ignore_ascii_case(name))
            })
    })
}

/// A drive (`C:\`) or UNC (`\\host`) prefix: a Windows path, whose `\` always separates.
fn windows_shaped(word: &str) -> bool {
    let b = word.as_bytes();
    word.starts_with("\\\\")
        || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
}

/// Whether a `\` in this whitespace-free word separates path segments (#5883): yes in a Windows path, and in any word
/// that cannot be a regex. `|`, `*` and `?` occur in a regex and in no Windows file name, so in a word holding one the
/// `\` is a regex escape (`'x|\.env'`); a bare `\.env` or `config(1)\.env` stays a path.
fn backslash_separates(word: &str) -> bool {
    windows_shaped(word) || !word.contains(['|', '*', '?'])
}

/// Whether a word of a shell command names a secret file (upstream's `namesSecretOperand`): a word with whitespace may
/// be a whole command handed to another interpreter (`powershell -c "type .\.env"`), so each of its pieces that holds
/// a `\` is judged on its own too.
pub(super) fn names_secret_operand(tok: &str) -> bool {
    let named = |w: &str| names_secret_by(w, backslash_separates(w));
    if !tok.contains(char::is_whitespace) {
        return named(tok);
    }
    named(tok) || tok.split_whitespace().any(|w| w.contains('\\') && named(w))
}

/// The brace groups a glob may hold: `{}` x 50,000 overflowed upstream's stack and is `glob-too-complex` there.
pub(super) const MAX_BRACE_GROUPS: usize = 256;

thread_local! {
    /// The bytes the brace expanders have read and written inside one `shell::judged` scan; `None` outside one.
    static EXPANDED: Cell<Option<usize>> = const { Cell::new(None) };
}

/// The bytes one scan's brace expansions may read and write together. A real command's take a few hundred; a 1 MiB
/// command of braced words would take 64 times its size, past the guard's time budget.
pub(super) const MAX_EXPANDED_BYTES: usize = 4 << 20;

/// Sets the scan's expansion count (`Some(0)` as `shell::judged` starts a scan), returning the one it replaces.
pub(super) fn set_expanded(n: Option<usize>) -> Option<usize> {
    EXPANDED.replace(n)
}

#[cfg(test)]
thread_local! {
    /// The bytes the brace expanders have read and written on this thread: a test bounds their work by it.
    pub(super) static EXPANSION_STEPS: Cell<usize> = const { Cell::new(0) };
}

/// Counts `n` bytes of the expanders' work, for that test.
#[cfg(test)]
fn step(n: usize) {
    EXPANSION_STEPS.with(|s| s.set(s.get() + n));
}
#[cfg(not(test))]
fn step(_: usize) {}

/// Charges `n` bytes to the scan's expansion budget; false once it is spent, and the bytes are not written.
fn charge(n: usize) -> bool {
    let Some(before) = EXPANDED.get() else {
        step(n);
        return true;
    };
    let spent = before.saturating_add(n);
    EXPANDED.set(Some(spent));
    let within = spent <= MAX_EXPANDED_BYTES;
    if within {
        step(n);
    }
    within
}

/// A brace word read once: literal text, or a `{…}` group's alternatives, each read the same way.
enum Part<'a> {
    Text(&'a str),
    Group(Vec<Vec<Part<'a>>>),
}

/// `glob` with its braces expanded; none when there are more than 64 alternatives or `MAX_BRACE_GROUPS` groups, or
/// past the scan's `MAX_EXPANDED_BYTES`. Each `{` closes at the `}` that brings its depth back (one left open leaves
/// the rest of the word as written), a group splits at its own commas, and a group with none is its inner text. The
/// word is read once and the alternatives multiplied out, so the cost is the input plus the words it expands to.
pub(super) fn expand_braces(glob: &str) -> Option<Vec<String>> {
    // upstream recurses once per group, so `{}` x 50,000 overflowed its stack: past the cap the glob is too complex
    if glob.matches('{').count() > MAX_BRACE_GROUPS || !charge(glob.len()) {
        return None;
    }
    let mut close = HashMap::new();
    let mut open = Vec::new();
    step(glob.len());
    for (i, c) in glob.bytes().enumerate() {
        match c {
            b'{' => open.push(i),
            b'}' => {
                if let Some(o) = open.pop() {
                    close.insert(o, i);
                }
            }
            _ => {}
        }
    }
    expand_parts(&parts(glob, &close, 0, glob.len()))
}

/// The parts of `s[i..end]`, given each `{`'s closing index.
fn parts<'a>(s: &'a str, close: &HashMap<usize, usize>, mut i: usize, end: usize) -> Vec<Part<'a>> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    while let Some(open) = b[i..end].iter().position(|&c| c == b'{').map(|p| i + p) {
        let Some(&shut) = close.get(&open).filter(|&&c| c < end) else {
            break;
        };
        step(open - i);
        out.push(Part::Text(&s[i..open]));
        let (mut alts, mut start, mut k) = (Vec::new(), open + 1, open + 1);
        while k < shut {
            step(1);
            match b[k] {
                // a nested group's commas are its own
                b'{' => k = close.get(&k).copied().unwrap_or(k),
                b',' => {
                    alts.push(parts(s, close, start, k));
                    start = k + 1;
                }
                _ => {}
            }
            k += 1;
        }
        alts.push(parts(s, close, start, shut));
        out.push(Part::Group(alts));
        i = shut + 1;
    }
    step(end - i);
    out.push(Part::Text(&s[i..end]));
    out
}

/// The words `parts` make, in bash's order (the first group's alternatives outermost); none past 64 or the budget.
fn expand_parts(parts: &[Part]) -> Option<Vec<String>> {
    let mut words = vec![String::new()];
    for part in parts {
        match part {
            Part::Text(t) => {
                if !charge(t.len() * words.len()) {
                    return None;
                }
                for w in &mut words {
                    w.push_str(t);
                }
            }
            Part::Group(alts) => {
                let mut ends = Vec::new();
                for alt in alts {
                    ends.extend(expand_parts(alt)?);
                    if ends.len() > MAX_GLOB_ALTERNATIVES {
                        return None;
                    }
                }
                if words.len() * ends.len() > MAX_GLOB_ALTERNATIVES {
                    return None;
                }
                let bytes = |v: &[String]| v.iter().map(String::len).sum::<usize>();
                if !charge(bytes(&words) * ends.len() + bytes(&ends) * words.len()) {
                    return None;
                }
                words = words
                    .iter()
                    .flat_map(|w| ends.iter().map(move |e| format!("{w}{e}")))
                    .collect();
            }
        }
    }
    Some(words)
}

/// `text` as bash expands its braces: each letter range `{X..Y}` or `{X..Y..N}` (any step taken as 1, a superset), then
/// the `{a,b}` lists (`expand_braces`); `None` past 64 words, `MAX_BRACE_GROUPS` ranges or the scan's budget. The ranges are read left to
/// right, one pass over the word per layer (a range a substitution forms, as in `{{a..b}..c}`, is the next layer's), so
/// a word of many ranges costs a few passes, not a copy of the word per range.
pub(super) fn expand_operand_word(text: &str) -> Option<Vec<String>> {
    let mut layer = vec![text.to_string()];
    let mut ranges = 0;
    loop {
        if !charge(layer.iter().map(String::len).sum()) {
            return None;
        }
        let mut next = Vec::with_capacity(layer.len());
        let mut changed = false;
        for word in &layer {
            let mut words = vec![String::new()];
            let mut rest = word.as_str();
            while let Some((start, end, from, to)) = letter_range(rest) {
                step(end);
                changed = true;
                ranges += 1;
                let letters = from.min(to)..=from.max(to);
                let n = letters.clone().count();
                if ranges > MAX_BRACE_GROUPS
                    || (next.len() + words.len()) * n > MAX_GLOB_ALTERNATIVES
                {
                    return None;
                }
                let before = &rest[..start];
                if n == 1 {
                    for w in &mut words {
                        w.push_str(before);
                        w.push(from);
                    }
                } else {
                    words = words
                        .iter()
                        .flat_map(|w| letters.clone().map(move |c| format!("{w}{before}{c}")))
                        .collect();
                }
                rest = &rest[end..];
            }
            step(rest.len());
            next.extend(words.into_iter().map(|w| w + rest));
        }
        layer = next;
        if !changed {
            break;
        }
    }
    let mut out = Vec::new();
    for word in layer {
        for alt in expand_braces(&word)? {
            out.push(alt);
            if out.len() > MAX_GLOB_ALTERNATIVES {
                return None;
            }
        }
    }
    Some(out)
}

/// The first `{X..Y}` or `{X..Y..N}` of `text` with letter ends: its byte span and its ends.
fn letter_range(text: &str) -> Option<(usize, usize, char, char)> {
    let b = text.as_bytes();
    (0..b.len()).find_map(|i| {
        let at = |k: usize| b.get(i + k).copied();
        let letter = |k: usize| at(k).filter(u8::is_ascii_alphabetic);
        let (from, to) = (letter(1)?, letter(4)?);
        (at(0)? == b'{' && at(2)? == b'.' && at(3)? == b'.').then_some(())?;
        let mut k = 5;
        if at(k) == Some(b'.') && at(k + 1) == Some(b'.') {
            k += 2 + usize::from(at(k + 2) == Some(b'-'));
            let digits = b[(i + k).min(b.len())..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .count();
            if digits == 0 {
                return None;
            }
            k += digits;
        }
        (at(k)? == b'}').then_some((i, i + k + 1, char::from(from), char::from(to)))
    })
}

enum Piece {
    Star,
    Any,
    Class(bool, Vec<(char, char)>),
    Lit(char),
}

/// A glob alternative as pieces: `*` and `?` stay in one segment, `[a-z]` and `[!a]` are classes. None for a class
/// no regular expression accepts (`[z-a]`), which upstream counts as selecting a secret.
fn pieces(alt: &str) -> Option<Vec<Piece>> {
    let cs: Vec<char> = alt.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            // a run of `*` matches what one does
            '*' if matches!(out.last(), Some(Piece::Star)) => {}
            '*' => out.push(Piece::Star),
            '?' => out.push(Piece::Any),
            '[' => match cs[i + 1..].iter().position(|&c| c == ']') {
                None => out.push(Piece::Lit('[')),
                Some(len) => {
                    let body = &cs[i + 1..i + 1 + len];
                    let (negated, body) = match body.first() {
                        Some('!' | '^') => (true, &body[1..]),
                        _ => (false, body),
                    };
                    let mut ranges = Vec::new();
                    let mut k = 0;
                    while k < body.len() {
                        if k + 2 < body.len() && body[k + 1] == '-' {
                            if body[k] > body[k + 2] {
                                return None;
                            }
                            ranges.push((body[k], body[k + 2]));
                            k += 3;
                        } else {
                            ranges.push((body[k], body[k]));
                            k += 1;
                        }
                    }
                    out.push(Piece::Class(negated, ranges));
                    i += len + 1;
                }
            },
            c => out.push(Piece::Lit(c)),
        }
        i += 1;
    }
    Some(out)
}

/// Whether the pieces match all of `s`, no piece crossing a `/`: one pass per piece from the last, each position's
/// answer kept, so a run of `*` costs its length times the name's, not a path per split. A glob of more
/// single-character pieces than `s` has characters matches nothing.
fn matches(ps: &[Piece], s: &[char]) -> bool {
    if ps.iter().filter(|p| !matches!(p, Piece::Star)).count() > s.len() {
        return false;
    }
    let n = s.len();
    // `after[j]`: the pieces after this one match `s[j..]`
    let mut after = vec![false; n + 1];
    after[n] = true;
    for p in ps.iter().rev() {
        let mut here = vec![false; n + 1];
        for j in (0..=n).rev() {
            let c = s.get(j).copied().filter(|&c| c != '/');
            here[j] = match p {
                Piece::Star => after[j] || (c.is_some() && here[j + 1]),
                Piece::Any => c.is_some() && after[j + 1],
                Piece::Lit(l) => c == Some(*l) && after[j + 1],
                Piece::Class(neg, ranges) => {
                    c.is_some_and(|c| ranges.iter().any(|&(a, b)| a <= c && c <= b) != *neg)
                        && after[j + 1]
                }
            };
        }
        after = here;
    }
    after[0]
}

fn alt_selects_secret(alt: &str) -> bool {
    if alt.is_empty() || alt.chars().all(|c| c == '*' || c == '?') {
        return false;
    }
    let wild = alt.find(['*', '?', '[']);
    let lit = wild.map_or(alt, |w| &alt[..w]);
    if wild.is_none() {
        if is_secret_basename(lit) {
            return true;
        }
    } else if lit.starts_with(".env.") {
        return true;
    }
    if !lit.is_empty() && (".env.".starts_with(lit) || ".secrets".starts_with(lit)) {
        return true;
    }
    let Some(ps) = pieces(alt) else {
        return true;
    };
    GLOB_PROBES
        .iter()
        .any(|probe| matches(&ps, &probe.chars().collect::<Vec<_>>()))
}

/// `Some("secret-read")` when a Grep glob can select a secret file, `Some("glob-too-complex")` when it cannot be
/// judged, none otherwise.
pub(super) fn classify_glob(glob: &str) -> Option<&'static str> {
    match expand_braces(&last_segment(glob).to_lowercase()) {
        None => Some("glob-too-complex"),
        Some(alts) => alts
            .iter()
            .any(|a| alt_selects_secret(a))
            .then_some("secret-read"),
    }
}
