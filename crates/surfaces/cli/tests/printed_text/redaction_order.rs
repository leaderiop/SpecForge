//! A value of `specforge.json` is redacted on its RAW text, then escaped, never the other way round (ADR 0230): once
//! text is escaped, the letter of a `\n` or the hex of a `\u202e` joins the run that follows it, so a token right
//! after an escaped character starts no run of its own and is shown whole. The rule [`redaction_order`] checks over
//! the production code of every crate (each read as Rust lexes it, [`Lexed`]), and its self-test.
//!
//! - `with_credentials_redacted`, which redacted a diagnostic's text after the diagnostic had escaped it, is gone, and
//!   no source names it.
//! - What a redaction (`redacted(`, `redacted_authority(`, `redacted_value(`, the door `redacted_printable(`,
//!   `holds_a_credential(`) reads is raw: its argument, and the `let` of its function that binds it when it is one
//!   name, calls no
//!   escape (`printable`, `json_document`, `remedy::command`, `escape_default`, `escape_debug`, the language server's
//!   `display::`, W204's `place`), formats nothing with `{:?}`, and reads no diagnostic's text (`.message`,
//!   `.suggestion`), which is escaped from the moment it is set.

use super::lexed::{self, Lexed};
use super::{call_args, sources};
use std::collections::BTreeMap;

/// The calls that read a value to mask its credentials.
const REDACTIONS: &[&str] = &[
    "redacted(",
    "redacted_authority(",
    "redacted_value(",
    "redacted_printable(",
    "holds_a_credential(",
];

/// What escapes text, or is text a diagnostic already escaped: none may stand in what a redaction reads.
const ESCAPED: &[&str] = &[
    "printable",
    "json_document",
    "command(",
    "escape_default",
    "escape_debug",
    "escape_unicode",
    "display::",
    "place(",
    ".message",
    ".suggestion",
];

/// Whether `c` may stand in an identifier.
fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Why `text` (code, with its literals' text in `source` from `offset`) is escaped text, if it is.
fn escaped(text: &str, lexed: &Lexed, source: &str, offset: usize) -> Option<String> {
    if let Some(token) = ESCAPED.iter().find(|token| text.contains(**token)) {
        return Some(format!("it reads `{}`", token.trim_end_matches('(')));
    }
    for (at, _) in text.match_indices("format!(") {
        if let Some(literal) = lexed.literal_after(offset + at)
            && source[literal.start..literal.end].contains(":?")
        {
            return Some("it formats with `{:?}`".to_string());
        }
    }
    None
}

/// The nearest `let name` statement that ends before byte `at` of `code`: from its `let` to its `;`.
fn binding<'a>(code: &'a str, at: usize, name: &str) -> Option<(usize, &'a str)> {
    let needle = format!("let {name}");
    // Only the function the call is in binds what it reads: a `let` of the same name in another one does not.
    let scope = code[..at]
        .match_indices("fn ")
        .filter(|(n, _)| !code[..*n].chars().next_back().is_some_and(ident_char))
        .map(|(n, _)| n)
        .last()
        .unwrap_or(0);
    let start = code[scope..at]
        .match_indices(&needle)
        .map(|(n, _)| scope + n)
        .filter(|n| {
            let after = code[n + needle.len()..].chars().next();
            // A whole name, in a statement that ends before the call: the call's own `let` binds its result.
            !after.is_some_and(ident_char) && code[*n..at].contains(';')
        })
        .last()?;
    let end = start + code[start..at].find(';')?;
    Some((start, &code[start..end]))
}

/// The one name `argument` reads, when it is one (`&name`, `name.as_str()`, `*name`).
fn one_name(argument: &str) -> Option<&str> {
    let name = argument
        .trim()
        .trim_start_matches(['&', '*'])
        .trim_end_matches(".as_str()")
        .trim_end_matches(".as_ref()")
        .trim();
    (!name.is_empty()
        && name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(ident_char))
    .then_some(name)
}

/// Every place the production code of `source` (the file `name`) redacts escaped text or names
/// `with_credentials_redacted`, one line each.
pub(super) fn redaction_order(name: &str, source: &str) -> Vec<String> {
    let lexed = Lexed::of(source);
    let code = lexed.production();
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let mut found = Vec::new();
    for (at, _) in code.match_indices("with_credentials_redacted") {
        found.push(format!(
            "{name}:{}: `with_credentials_redacted` redacts a diagnostic's escaped text: redact each value raw",
            line_of(at)
        ));
    }
    for call in REDACTIONS {
        for (at, _) in code.match_indices(call) {
            if code[..at].chars().next_back().is_some_and(ident_char) {
                continue;
            }
            let open = at + call.len();
            let argument = call_args(&code, open);
            let why = escaped(argument, &lexed, source, open).or_else(|| {
                let one = one_name(argument)?;
                let (start, bound) = binding(&code, at, one)?;
                escaped(bound, &lexed, source, start)
                    .map(|why| format!("`{one}` is bound where {why}"))
            });
            if let Some(why) = why {
                found.push(format!(
                    "{name}:{}: `{}..)` reads escaped text: {why}",
                    line_of(at),
                    call
                ));
            }
        }
    }
    found
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn every_crate_redacts_a_value_on_its_raw_text() {
    let root = specforge_repo_root::repo_root();
    let mut found = Vec::new();
    let mut read = 0;
    for layer in std::fs::read_dir(root.join("crates")).unwrap() {
        let layer = layer.unwrap().path();
        if !layer.is_dir() {
            continue;
        }
        for krate in std::fs::read_dir(&layer).unwrap() {
            let src = krate.unwrap().path().join("src");
            if !src.is_dir() {
                continue;
            }
            let mut files = Vec::new();
            sources(&src, &mut files);
            let texts: BTreeMap<String, String> = files
                .iter()
                .map(|file| {
                    let name = file
                        .strip_prefix(&src)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    (name, std::fs::read_to_string(file).unwrap())
                })
                .collect();
            let tests = lexed::test_only(&texts);
            for (name, text) in &texts {
                if !tests.contains(name) {
                    let path = src.join(name);
                    let shown = path
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    found.extend(redaction_order(&shown, text));
                    read += 1;
                }
            }
        }
    }
    assert!(read > 500, "the scan read {read} sources: crates/ moved");
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_redaction_order_scan_finds_every_way_to_redact_escaped_text() {
    let planted = r#"
fn a(text: &str, entry: &Entry, d: Diagnostic, value: &Value) {
    let one = redacted(&printable(text));
    let two = credential_shape::redacted(&specforge_common::remedy::printable(text));
    let escaped = printable(text);
    let three = redacted(&escaped);
    let four = redacted(&format!("'{:?}' is no host", text));
    let five = redacted(&d.message);
    let six = redacted_printable(&json_document(&entry.alias, false).unwrap());
    let seven = redacted(&command("specforge remove {}", &[text]));
    let eight = d.with_credentials_redacted();
    let quoted = place(&[(text, false)]);
    let nine = holds_a_credential(quoted.as_str());
    let ten = redacted_authority(&text.escape_default().to_string());
    let eleven = redacted(&display::code(text));
    // Each through the door, or redacted raw and then escaped: none is found.
    let fine = redacted_printable(text);
    let name = redacted_printable(name);
    let fine = printable(&redacted(text));
    let raw = entry.alias.clone();
    let fine = redacted(&raw);
    let fine = redacted_value(value);
    let fine = redacted(&format!("{}/{}", entry.root, entry.path));
    let fine = command("specforge remove {}", &[&redacted(text)]);
    let fine = place(&[(&redacted(text), false)]);
    let fine = is_redacted(&printable(text));
}

fn b(name: &str) {
    // `name` is this function's raw parameter: the `let name` of `a` binds another.
    let fine = redacted_printable(name);
}

#[cfg(test)]
mod tests {
    fn quiet() {
        let in_a_test = redacted(&printable("x"));
        let d = d.with_credentials_redacted();
    }
}
"#;
    let found = redaction_order("planted.rs", planted);
    let lines: Vec<usize> = found
        .iter()
        .map(|f| f.split(':').nth(1).unwrap().parse().unwrap())
        .collect();
    assert_eq!(
        lines,
        vec![11, 3, 4, 6, 7, 8, 10, 15, 14, 9, 13],
        "{}",
        found.join("\n")
    );
}
