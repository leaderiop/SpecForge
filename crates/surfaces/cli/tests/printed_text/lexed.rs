//! A CLI source read as Rust lexes it, so the rules of `printed_text.rs` look at code only: comments (a line comment, a
//! block comment however nested) and the inside of every literal (a string, a byte or C string, a raw string `r"…"` or
//! `r#"…"#` whose `\` escapes nothing, a character or byte literal, not a lifetime) are blanked, each byte a space and
//! every line break kept, so an offset and a line number still hold. An item compiled only for tests is one under
//! `#[cfg(test)]`, or under a `cfg` that holds only when tests are built (`feature = "testing"`, which only a
//! dev-dependency enables, `any(..)` of such predicates, `all(..)` holding one): an attribute on that item, found in
//! the code and never in a comment or a string.

use std::collections::{BTreeMap, BTreeSet};

/// A literal of the source: where its text starts and ends (inside its quotes), and whether it is raw.
#[derive(Clone, Copy, Debug)]
pub(super) struct Literal {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) raw: bool,
}

/// A source as its code: comments and the inside of literals blanked, and the literals' places in the source.
pub(super) struct Lexed {
    pub(super) code: String,
    pub(super) literals: Vec<Literal>,
    /// The source itself: what a literal of a `cfg` says.
    source: String,
}

fn ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

impl Lexed {
    pub(super) fn of(source: &str) -> Self {
        let bytes = source.as_bytes();
        let mut code = bytes.to_vec();
        let mut literals = Vec::new();
        let blank = |code: &mut Vec<u8>, from: usize, to: usize| {
            for byte in &mut code[from..to] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        };
        let mut i = 0;
        while i < bytes.len() {
            let starts_a_token = i == 0 || !ident(bytes[i - 1]);
            match bytes[i] {
                b'/' if bytes.get(i + 1) == Some(&b'/') => {
                    let end = source[i..].find('\n').map_or(bytes.len(), |n| i + n);
                    blank(&mut code, i, end);
                    i = end;
                }
                b'/' if bytes.get(i + 1) == Some(&b'*') => {
                    let (mut depth, mut j) = (1usize, i + 2);
                    while j < bytes.len() && depth > 0 {
                        if bytes[j] == b'/' && bytes.get(j + 1) == Some(&b'*') {
                            depth += 1;
                            j += 2;
                        } else if bytes[j] == b'*' && bytes.get(j + 1) == Some(&b'/') {
                            depth -= 1;
                            j += 2;
                        } else {
                            j += 1;
                        }
                    }
                    blank(&mut code, i, j);
                    i = j;
                }
                // `r"…"`, `r#"…"#`, `br"…"`, `cr#"…"#`: the prefix starts a token, and no escape ends it early.
                b'b' | b'c' | b'r' if starts_a_token => {
                    let r = if bytes[i] == b'r' { i } else { i + 1 };
                    let hashes = bytes
                        .get(r + 1..)
                        .unwrap_or(&[])
                        .iter()
                        .take_while(|b| **b == b'#')
                        .count();
                    if bytes.get(r) == Some(&b'r') && bytes.get(r + 1 + hashes) == Some(&b'"') {
                        let open = r + 1 + hashes;
                        let closing = format!("\"{}", "#".repeat(hashes));
                        let close = source[open + 1..]
                            .find(&closing)
                            .map_or(bytes.len(), |n| open + 1 + n);
                        literals.push(Literal {
                            start: open + 1,
                            end: close,
                            raw: true,
                        });
                        blank(&mut code, open + 1, close);
                        i = (close + closing.len()).min(bytes.len());
                    } else {
                        // An identifier (or a `b'…'`/`b"…"` prefix): its quote is read next.
                        i += 1;
                        while i < bytes.len() && ident(bytes[i]) && bytes[i - 1] != b'b' {
                            i += 1;
                        }
                    }
                }
                b'"' => {
                    let mut j = i + 1;
                    while j < bytes.len() && bytes[j] != b'"' {
                        j += if bytes[j] == b'\\' { 2 } else { 1 };
                    }
                    let close = j.min(bytes.len());
                    literals.push(Literal {
                        start: i + 1,
                        end: close,
                        raw: false,
                    });
                    blank(&mut code, i + 1, close);
                    i = close + 1;
                }
                // A character literal (`'"'`, `'\''`, `'é'`), never a lifetime or a label (`'a`, `'static`).
                b'\'' => {
                    let close = if bytes.get(i + 1) == Some(&b'\\') {
                        let mut j = i + 3;
                        while j < bytes.len() && bytes[j] != b'\'' {
                            j += 1;
                        }
                        Some(j)
                    } else {
                        source[i + 1..]
                            .chars()
                            .next()
                            .map(|c| i + 1 + c.len_utf8())
                            .filter(|after| bytes.get(*after) == Some(&b'\''))
                    };
                    match close {
                        Some(close) => {
                            blank(&mut code, i + 1, close);
                            i = close + 1;
                        }
                        None => i += 1,
                    }
                }
                byte if ident(byte) => {
                    while i < bytes.len() && ident(bytes[i]) {
                        i += 1;
                    }
                }
                _ => i += 1,
            }
        }
        Lexed {
            code: String::from_utf8(code).expect("blanking writes ASCII over whole characters"),
            literals,
            source: source.to_string(),
        }
    }

    /// The first literal that starts at or after `at` in the code.
    pub(super) fn literal_after(&self, at: usize) -> Option<Literal> {
        self.literals.iter().copied().find(|l| l.start >= at)
    }

    /// Where each item compiled only for tests lies, its attribute included: to its `;` or the bracket that closes its
    /// body; an inner `#![cfg(…)]` of that kind makes the whole file one.
    pub(super) fn test_items(&self) -> Vec<(usize, usize)> {
        let code = self.code.as_bytes();
        let mut found = Vec::new();
        for (at, _) in self.code.match_indices('#') {
            let Some((inner, after)) = cfg_test(&self.code, &self.source, at) else {
                continue;
            };
            if inner {
                return vec![(0, code.len())];
            }
            found.push((at, item_end(code, after)));
        }
        found
    }

    /// The code with every item under `#[cfg(test)]` blanked.
    pub(super) fn production(&self) -> String {
        let mut code = self.code.clone().into_bytes();
        for (from, to) in self.test_items() {
            for byte in &mut code[from..to] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
        String::from_utf8(code).expect("blanking writes ASCII over whole characters")
    }

    /// Each `mod name;` the file declares, and whether it is under `#[cfg(test)]`.
    pub(super) fn modules(&self) -> Vec<(String, bool)> {
        let tests = self.test_items();
        let code = &self.code;
        let mut found = Vec::new();
        for (at, _) in code.match_indices("mod") {
            let before = at.checked_sub(1).map(|b| code.as_bytes()[b]);
            if before.is_some_and(ident) {
                continue;
            }
            let rest = &code[at + 3..];
            let name_at = rest.len() - rest.trim_start().len();
            if name_at == 0 {
                continue;
            }
            let rest = &rest[name_at..];
            let name: String = rest
                .bytes()
                .take_while(|b| ident(*b))
                .map(char::from)
                .collect();
            if name.is_empty() || !rest[name.len()..].trim_start().starts_with(';') {
                continue;
            }
            let test = tests.iter().any(|(from, to)| (*from..*to).contains(&at));
            found.push((name, test));
        }
        found
    }
}

/// Whether `#` at `at` starts a `cfg` attribute that holds only when tests are built (any spacing): `#[cfg(test)]`,
/// `#[cfg(feature = "testing")]`, `#[cfg(any(test, feature = "testing"))]`, `#[cfg(all(test, …))]`; whether it is the
/// inner `#![…]`, and where it ends. `code` is the blanked code, `source` the source a feature's name is read from.
fn cfg_test(code: &str, source: &str, at: usize) -> Option<(bool, usize)> {
    let mut rest = code[at + 1..].trim_start();
    let inner = rest.starts_with('!');
    if inner {
        rest = rest[1..].trim_start();
    }
    for token in ["[", "cfg", "("] {
        rest = rest.strip_prefix(token)?.trim_start();
    }
    let (only_tests, rest) = predicate(code, source, rest)?;
    let rest = rest.trim_start().strip_prefix(')')?.trim_start();
    let rest = rest.strip_prefix(']')?;
    only_tests.then_some((inner, code.len() - rest.len()))
}

/// The `cfg` predicate `rest` starts with, read: whether it holds only when tests are built, and what follows it.
/// `test` and `feature = "testing"` do; `any(..)` does when each of its predicates does, `all(..)` when one does;
/// any other name, feature or `not(..)` does not. `None` when it is no predicate.
fn predicate<'c>(code: &'c str, source: &str, rest: &'c str) -> Option<(bool, &'c str)> {
    let rest = rest.trim_start();
    let name_end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let (name, after) = rest.split_at(name_end);
    let after = after.trim_start();
    match name {
        "any" | "all" | "not" => {
            let mut inside = after.strip_prefix('(')?;
            let mut each = Vec::new();
            loop {
                inside = inside.trim_start();
                if let Some(closed) = inside.strip_prefix(')') {
                    let only_tests = match name {
                        "any" => !each.is_empty() && each.iter().all(|t| *t),
                        "all" => each.iter().any(|t| *t),
                        _ => false,
                    };
                    return Some((only_tests, closed));
                }
                let (only_tests, next) = predicate(code, source, inside)?;
                each.push(only_tests);
                inside = next.trim_start();
                inside = inside.strip_prefix(',').unwrap_or(inside);
            }
        }
        "test" => Some((true, after)),
        "" => None,
        _ => match after.strip_prefix('=') {
            // `feature = "…"`: the literal is blanked in `code`; its text is the source's at the same place.
            Some(value) => {
                let value = value.trim_start();
                let open = code.len() - value.len();
                let close = open + 1 + value.get(1..)?.find('"')?;
                let text = source.get(open + 1..close)?;
                Some((name == "feature" && text == "testing", &code[close + 1..]))
            }
            None => Some((false, after)),
        },
    }
}

/// Where the item that starts at `at` ends: after its `;` at depth 0, or after the `}` that closes its first `{`.
/// The code is blanked, so every bracket in it is code.
fn item_end(code: &[u8], at: usize) -> usize {
    let mut depth = 0usize;
    let mut braced = false;
    for (i, byte) in code.iter().enumerate().skip(at) {
        match byte {
            b'{' => {
                if depth == 0 {
                    braced = true;
                }
                depth += 1;
            }
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && braced {
                    return i + 1;
                }
            }
            b';' if depth == 0 => return i + 1,
            _ => {}
        }
    }
    code.len()
}

/// The files of `sources` (each by its path from the crate's `src/`, `/`-separated) reached only through a
/// `#[cfg(test)] mod` (or a `mod` a test-only file declares): a test module, never a file skipped by its name. A file
/// no `mod` reaches, or one reached by a production `mod` too, is production.
pub(super) fn test_only(sources: &BTreeMap<String, String>) -> BTreeSet<String> {
    let declared: Vec<(String, Vec<(String, bool)>)> = sources
        .iter()
        .map(|(path, source)| (path.clone(), Lexed::of(source).modules()))
        .collect();
    let mut test_only = BTreeSet::new();
    loop {
        let mut reached: BTreeMap<String, (bool, bool)> = BTreeMap::new();
        for (path, modules) in &declared {
            let parent = path.rsplit_once('/').map_or("", |(dir, _)| dir);
            let stem = path
                .rsplit('/')
                .next()
                .unwrap_or(path)
                .trim_end_matches(".rs");
            let dir = match stem {
                "main" | "lib" | "mod" => parent.to_string(),
                _ if parent.is_empty() => stem.to_string(),
                _ => format!("{parent}/{stem}"),
            };
            for (name, test) in modules {
                let test = *test || test_only.contains(path);
                let at = |file: &str| {
                    if dir.is_empty() {
                        file.to_string()
                    } else {
                        format!("{dir}/{file}")
                    }
                };
                let child = [at(&format!("{name}.rs")), at(&format!("{name}/mod.rs"))]
                    .into_iter()
                    .find(|candidate| sources.contains_key(candidate));
                if let Some(child) = child {
                    let entry = reached.entry(child).or_default();
                    if test { entry.0 = true } else { entry.1 = true }
                }
            }
        }
        let next: BTreeSet<String> = reached
            .into_iter()
            .filter(|(_, (by_test, by_production))| *by_test && !by_production)
            .map(|(path, _)| path)
            .collect();
        if next == test_only {
            return test_only;
        }
        test_only = next;
    }
}
