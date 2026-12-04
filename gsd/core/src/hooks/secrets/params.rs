//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the operand check of `findSecretRead`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #6132 (`paramVariants`, `paramVariantsMatch`, `paramOperatorEnd`, `paramCloseIndex`,
//! `unquoteParamWord`, `findSecretReadWithDefaults`, `splitOutsideParams`): a word holding `${name<op>WORD}` expands
//! to WORD when the variable is unset (`-`, `:-`, `=`, `:=`) or set (`+`, `:+`), and to nothing otherwise; an empty
//! `${}` expands to nothing (zsh). The guard cannot know the variable, so each such expansion is taken both ways and
//! every combination is a name the command can read: `cat ${x:-.env}`, `cat ${x:+a}$'.env'`, `cat .env${}`. A default
//! can hold another (`${x:-${y:-.env}}`): the variants are expanded again, 32 levels deep. Past 4096 variants (256 for a
//! script, scanned in full once each), 32 levels, 256 KiB of word or 2 MB of variants, the word cannot be read
//! exhaustively and the scan stops as too complex, where upstream reports the word as a read
//! (`[expansion-too-complex]`).

use super::ansi_c::{self, Shell};
use super::scan::find_secret_read;
use super::shell::{Stop, stop};

/// How many variants of one word are judged.
pub(super) const MAX_PARAM_VARIANTS: usize = 4096;
/// How many variants of one script are scanned.
const MAX_SCRIPT_VARIANTS: usize = 256;
/// How many times the variants are expanded again.
pub(super) const MAX_PARAM_LEVELS: usize = 32;
/// The longest word expanded.
const MAX_PARAM_TEXT: usize = 262_144;
/// The characters a word's variants may add up to.
const MAX_PARAM_VARIANT_CHARS: usize = 2_000_000;

/// The byte index of the `}` closing the `${` whose text starts at `i`: quotes, `$'…'` spans and nested `${` are read.
pub(super) fn close(text: &str, mut i: usize) -> Option<usize> {
    let b = text.as_bytes();
    let mut depth = 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'\'' => i += text[i + 1..].find('\'')? + 1,
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'$' if b.get(i + 1) == Some(&b'\'') => {
                i += 2;
                while *b.get(i)? != b'\'' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'$' if b.get(i + 1) == Some(&b'{') => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// `text` split on whitespace outside a `${…}`, whose subscript or default may hold a space.
pub(super) fn split_outside(text: &str) -> Vec<String> {
    let (mut fields, mut current) = (Vec::new(), String::new());
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '$' && text[i + 1..].starts_with('{') {
            let end = close(text, i + 2).map_or(text.len(), |e| e + 1);
            current += &text[i..end];
            while chars.peek().is_some_and(|&(j, _)| j < end) {
                chars.next();
            }
        } else if c.is_whitespace() {
            if !current.is_empty() {
                fields.push(std::mem::take(&mut current));
            }
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        fields.push(current);
    }
    fields
}

/// `text` with every balanced `${…}` removed: whitespace left in it makes the word a script or a sentence, whose own
/// spaces separate no fields.
fn outside(text: &str) -> String {
    let (mut out, mut pos) = (String::new(), 0);
    while let Some(open) = text[pos..].find("${").map(|o| o + pos) {
        out += &text[pos..open];
        let Some(c) = close(text, open + 2) else {
            return out;
        };
        pos = c + 1;
    }
    out + &text[pos..]
}

/// Where the operator of a `${…}`'s inner text ends (just past `-`, `:-`, `+`, `:+`, `=` or `:=`), or `None` when it
/// has none: after zsh's prefix flags (`=`, `~`, `^`, `+`), a `(flags)` group, any number of nested `${…}` then a name
/// (also `!name`), a positional or special parameter, or nothing (zsh), and a quote-aware `[subscript]`.
fn operator_end(inner: &str) -> Option<usize> {
    let b = inner.as_bytes();
    let mut i = b.iter().take_while(|c| b"=~^+".contains(c)).count();
    if b.get(i) == Some(&b'(') {
        let (mut depth, mut j) = (0, i);
        while j < b.len() {
            match b[j] {
                b'\\' => j += 1,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            j += 1;
        }
        if j >= b.len() {
            return None;
        }
        i = j + 1;
    }
    while inner[i..].starts_with("${") {
        i = close(inner, i + 2)? + 1;
    }
    if b.get(i) == Some(&b'!') {
        i += 1;
    }
    let word = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_';
    match b.get(i) {
        Some(c) if c.is_ascii_alphabetic() || *c == b'_' => {
            i += b[i..].iter().take_while(|c| word(c)).count()
        }
        Some(c) if c.is_ascii_digit() => {
            i += b[i..].iter().take_while(|c| c.is_ascii_digit()).count()
        }
        Some(c) if b"@*!?#$-".contains(c) => i += 1,
        _ => {}
    }
    if b.get(i) == Some(&b'[') {
        let (mut depth, mut j) = (0, i);
        while j < b.len() {
            match b[j] {
                b'\\' => j += 1,
                q @ (b'\'' | b'"') => j = j + 1 + inner[j + 1..].find(char::from(q))?,
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            j += 1;
        }
        if j >= b.len() {
            return None;
        }
        i = j + 1;
    }
    if b.get(i) == Some(&b':') {
        i += 1;
    }
    b.get(i).filter(|c| b"-+=".contains(c)).map(|_| i + 1)
}

/// WORD with its quotes and backslashes removed as the shell removes them, a `$'…'` span decoded as bash decodes it;
/// `None` for a span with no value.
fn unquote(word: &str) -> Option<String> {
    let w: Vec<char> = word.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < w.len() {
        match (w[i], w.get(i + 1)) {
            // a line continuation: the shell removes both
            ('\\', Some('\n')) => i += 1,
            ('\\', next) => {
                out.extend(next);
                i += 1;
            }
            ('\'', _) => {
                let j = (i + 1..w.len()).find(|&j| w[j] == '\'').unwrap_or(w.len());
                out.extend(&w[i + 1..j]);
                i = j;
            }
            ('"', _) | ('$', Some('"')) => {
                let mut j = if w[i] == '"' { i + 1 } else { i + 2 };
                while j < w.len() && w[j] != '"' {
                    match (w[j], w.get(j + 1)) {
                        ('\\', Some('\n')) => j += 2,
                        ('\\', Some(&n)) if "\"\\$`".contains(n) => {
                            out.push(n);
                            j += 2;
                        }
                        (c, _) => {
                            out.push(c);
                            j += 1;
                        }
                    }
                }
                i = j;
            }
            ('$', Some('\'')) => {
                let end = ansi_c::quote_end(&w, i + 1);
                let raw: String = w[i + 2..end.unwrap_or(w.len())].iter().collect();
                out += &String::from_utf8_lossy(&ansi_c::decode(&raw, Shell::Bash)?);
                i = end.unwrap_or(w.len());
            }
            (c, _) => out.push(c),
        }
        i += 1;
    }
    Some(out)
}

/// The words `text` can expand to, each `${name<op>WORD}` replaced by its unquoted WORD and by nothing, an empty `${}`
/// by nothing; any other `${…}` is kept. Empty when nothing changes; `None` past `cap` variants (or the characters they
/// add up to), or for an unbalanced `${` holding an operator. A script past the cap (`linear`) gets each expansion
/// taken on its own with the others empty, all of them, and none.
fn variants(text: &str, cap: usize, linear: bool) -> Option<Vec<String>> {
    // a literal is a part of one choice
    let mut parts: Vec<Vec<String>> = Vec::new();
    let (mut pos, mut changed) = (0, false);
    loop {
        let open = text[pos..].find("${").map(|o| o + pos);
        parts.push(vec![text[pos..open.unwrap_or(text.len())].to_string()]);
        let Some(open) = open else {
            break;
        };
        let Some(c) = close(text, open + 2) else {
            // `${x:-"${y:-.env}}`: what follows an operator may still be read
            if operator_end(&text[open + 2..]).is_some() {
                return None;
            }
            parts.push(vec![text[open..].to_string()]);
            break;
        };
        let (inner, whole) = (&text[open + 2..c], &text[open..=c]);
        let choices = match (inner.is_empty(), operator_end(inner)) {
            (true, _) => vec![String::new()],
            (false, Some(end)) => match unquote(&inner[end..]) {
                Some(v) if !v.is_empty() => vec![v, String::new()],
                _ => vec![String::new()],
            },
            (false, None) => vec![whole.to_string()],
        };
        changed |= choices != [whole];
        parts.push(choices);
        pos = c + 1;
    }
    if !changed {
        return Some(Vec::new());
    }
    let groups = parts.iter().filter(|p| p.len() > 1).count();
    if 1usize << groups.min(30) <= cap {
        let (mut out, mut chars) = (vec![String::new()], 0);
        for choices in &parts {
            let mut next = Vec::with_capacity(out.len() * choices.len());
            for v in &out {
                for c in choices {
                    chars += v.len() + c.len();
                    next.push(format!("{v}{c}"));
                }
            }
            if chars > MAX_PARAM_VARIANT_CHARS {
                return linear.then(|| one_by_one(&parts));
            }
            out = next;
        }
        return Some(out);
    }
    linear.then(|| one_by_one(&parts))
}

/// A script's variants past the cap: every expansion taken, none, and each one alone. A name assembled from several of
/// them is not seen there (upstream's gap); the operand check keeps the full product.
fn one_by_one(parts: &[Vec<String>]) -> Vec<String> {
    let build = |take: &dyn Fn(usize) -> bool| -> String {
        parts
            .iter()
            .enumerate()
            .map(|(k, p)| {
                if p.len() > 1 && !take(k) {
                    ""
                } else {
                    p[0].as_str()
                }
            })
            .collect()
    };
    let optional: Vec<usize> = (0..parts.len()).filter(|&k| parts[k].len() > 1).collect();
    let mut out = vec![build(&|_| true), build(&|_| false)];
    out.extend(optional.iter().map(|&chosen| build(&|k| k == chosen)));
    out
}

/// A word that cannot be read exhaustively: the scan stops as too complex, and the word is the hit.
fn too_complex(text: &str) -> Option<String> {
    stop(Stop::Variants);
    Some(text.to_string())
}

/// The first variant of `text` (or a field of one, where an unquoted expansion splits) that `check` accepts, expanded
/// again until none holds a default; `text` when it cannot be read exhaustively, the scan stopped as too complex.
pub(super) fn matching(text: &str, check: impl Fn(&str) -> bool) -> Option<String> {
    if !text.as_bytes().windows(2).any(|w| w == b"${") {
        return None;
    }
    if text.len() > MAX_PARAM_TEXT {
        return too_complex(text);
    }
    // an unquoted expansion's value is split into fields only in a word with no whitespace of its own
    let split_fields = !outside(text).contains(char::is_whitespace);
    let mut layer = vec![text.to_string()];
    for _ in 0..MAX_PARAM_LEVELS {
        let mut next = Vec::new();
        for word in &layer {
            let Some(expanded) = variants(word, MAX_PARAM_VARIANTS, !split_fields) else {
                return too_complex(text);
            };
            for v in expanded {
                if check(&v) {
                    return Some(v);
                }
                if split_fields && let Some(field) = v.split_whitespace().find(|f| check(f)) {
                    return Some(field.to_string());
                }
                if v.contains("${") {
                    next.push(v);
                }
            }
        }
        if next.is_empty() {
            return None;
        }
        if next.len() > MAX_PARAM_VARIANTS {
            return too_complex(text);
        }
        layer = next;
    }
    too_complex(text)
}

/// The first secret file a script reads, as written and with each `${…}` default expanded, so `eval ${x:-cat .env}`
/// reads what `eval cat .env` does.
pub(super) fn find_secret_read_with_defaults(text: &str, depth: usize) -> Option<String> {
    find_secret_read(text, depth).or_else(|| {
        text.contains("${")
            .then(|| in_variants(text, depth))
            .flatten()
    })
}

fn in_variants(text: &str, depth: usize) -> Option<String> {
    if text.len() > MAX_PARAM_TEXT {
        return too_complex(text);
    }
    let mut layer = vec![text.to_string()];
    for _ in 0..MAX_PARAM_LEVELS {
        let mut next = Vec::new();
        for word in &layer {
            let Some(expanded) = variants(word, MAX_SCRIPT_VARIANTS, true) else {
                return too_complex(text);
            };
            for v in expanded {
                if let Some(hit) = find_secret_read(&v, depth) {
                    return Some(hit);
                }
                if v.contains("${") {
                    next.push(v);
                }
            }
        }
        if next.is_empty() {
            return None;
        }
        if next.len() > MAX_SCRIPT_VARIANTS {
            return too_complex(text);
        }
        layer = next;
    }
    too_complex(text)
}
