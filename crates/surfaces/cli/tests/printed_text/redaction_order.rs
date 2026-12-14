//! A value of `specforge.json` is masked on its RAW text, then escaped, never the other way round (ADR 0230): once
//! text is escaped, the letter of a `\n` or the hex of a `\u{202e}` joins the run that follows it, so a token right
//! after an escaped character starts no run of its own and is shown whole.
//!
//! Types hold the rule (D-24(2)). Masking is private to `specforge_common`; outside it a value reaches display text
//! through its doors, which mask raw text first and escape after (`credential_shape::redacted_printable`,
//! `redacted_command`), or through the typed entry points that mask without escaping (`redacted_value` on a JSON
//! value, `redacted_authority` on a host, `holds_a_credential`). Escaping returns `remedy::Escaped`, which is no
//! `&str` (no `Deref`, `AsRef<str>` or `Borrow<str>`), so `redacted_printable(&printable(text))` does not compile: the
//! `compile_fail` doc-tests on `Escaped` prove it for every entry point.
//!
//! What types cannot see, [`redaction_order`] checks over the production code of every crate (each file read as Rust
//! lexes it, [`Lexed`], a crate's files together): what an entry point reads (its whole argument; when that is one
//! name, the `let` that binds it in its function, followed through each `let` that binds it to another one name, and
//! every write into those names before the call: `write!`, `push_str`, `push`, `+=`) is no escaped text turned back
//! into a `String` by hand:
//!
//! - an escape called by its name, its path or a `use … as` alias of the crate (a `pub use … as` re-export in one
//!   file reaches every file): `printable`, `printable_lines`, `printable_json`, `json_document`, `hold_printable`,
//!   `remedy::command`, the doors themselves (`redacted_printable`, `redacted_command`, the CLI's `masked_line`),
//!   W204's `place`, and a library that escapes as it writes (`serde_json::to_string`, `to_string_pretty`, `to_vec`,
//!   `to_vec_pretty`, `to_writer`, `Url::parse`'s serialization, a JSON value's `to_string()`: `json!(…)`, or a name
//!   its function types or binds as a `Value`), the language server's `display::`;
//! - a method that escapes (`escape_default`, `escape_debug`, `escape_unicode`), or `{:?}`/`{:#?}` in a format;
//! - a diagnostic's text (`.message`, `.help`, `.suggestion`), escaped from the moment it is set.
//!
//! A name matches as a whole word, and a free function's only as a call not after `.`: `printable_text`,
//! `subcommand(`, `self.command(` and `describe_printable_width(` are none of them. `with_credentials_redacted`, which
//! masked a diagnostic's text after it was escaped, is gone, and no source names it.
//!
//! What the scan does not follow, each written down as a plant it must not find: escaped text turned back by hand and
//! handed to a function of the crate that masks its parameter (a wrapper, one that formats or rebinds its parameter, a
//! closure, an iterator's closure, a macro, a method called by its path). The conversion is explicit at the call
//! (`.to_string()`, `format!`), where a review reads it; with none, each fails to compile. An escape a library's
//! `Display` does inside a value passed whole (serde's error quotes a string with `{:?}`, the `url` crate writes a URL
//! percent-encoded) is pinned end to end: the registry tests read E067 for a wrong-typed member
//! (`a_wrong_typed_member_is_named_with_its_type_and_its_value_unquoted`) and a root after every escape
//! (`a_registries_root_masks_a_key_after_any_escape`, `a_key_after_any_escape_in_a_root_is_masked_in_r005_and_r004`),
//! and the CLI test `registry_keys` reads them through every command that names a registry, human and JSON, and over
//! MCP.

use super::lexed::{self, Lexed};
use super::{call_args, sources};
use std::collections::BTreeMap;

/// The entry points that mask what they read: common's, by name (a path's last name), and one by its path.
const ENTRIES: &[&str] = &[
    "redacted",
    "redacted_printable",
    "redacted_command",
    "redacted_authority",
    "redacted_value",
    "holds_a_credential",
    "package::invalid",
];

/// The free functions whose text is escaped: a call of one (a whole word, not after `.`) may not stand in what an
/// entry point reads.
const ESCAPES: &[&str] = &[
    "printable",
    "printable_lines",
    "printable_json",
    "json_document",
    "hold_printable",
    "command",
    "redacted_printable",
    "redacted_command",
    "place",
    "to_string",
    "to_string_pretty",
    "to_vec",
    "to_vec_pretty",
    "to_writer",
];

/// The methods that escape a value's text (after `.`).
const METHODS: &[&str] = &["escape_default", "escape_debug", "escape_unicode"];

/// A diagnostic's text, escaped as it is set: a field (after `.`, never called).
const FIELDS: &[&str] = &["message", "help", "suggestion"];

/// Paths that escape: the language server's display door, and the `url` crate's writing of a URL.
const PATHS: &[&str] = &["display::", "Url::parse"];

/// The macros whose literal formats its arguments: a `?}` placeholder in one writes a value with `{:?}`'s escapes.
const FORMATTING: &[&str] = &["format!", "write!", "writeln!", "format_args!"];

/// Whether `c` may stand in an identifier.
fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The identifier `text` starts with.
fn head(text: &str) -> &str {
    let end = text.find(|c: char| !ident_char(c)).unwrap_or(text.len());
    &text[..end]
}

/// Each place `name` (a name, or a path such as `package::invalid`) stands in `code` as a whole word: not the tail
/// of a longer name, nor the head of one.
fn words<'a>(code: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    code.match_indices(name)
        .map(|(at, _)| at)
        .filter(move |at| {
            !code[..*at].chars().next_back().is_some_and(ident_char)
                && !(name.ends_with(ident_char)
                    && code[at + name.len()..]
                        .chars()
                        .next()
                        .is_some_and(ident_char))
        })
}

/// Where `name` is called as a free function in `code` (a whole word, not after `.`, its `(` next): the offset of
/// the `(`'s end, where its arguments start.
fn calls<'a>(code: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    words(code, name).filter_map(move |at| {
        let after_dot =
            code[..at].trim_end().ends_with('.') && !code[..at].trim_end().ends_with("..");
        let rest = &code[at + name.len()..];
        let open = rest.len() - rest.trim_start().len();
        // Its own `fn` line is no call.
        let defined = code[..at].trim_end().ends_with("fn");
        (!after_dot && !defined && rest[open..].starts_with('('))
            .then_some(at + name.len() + open + 1)
    })
}

/// Each `use … as …` of `code` (`use a::printable as shown;`, `pub(crate) use a::{redacted as mask, b}`): the alias
/// and the name it stands for.
fn renames(code: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for at in words(code, "use") {
        let statement = &code[at..code[at..].find(';').map_or(code.len(), |n| at + n)];
        for (n, _) in statement.match_indices(" as ") {
            let before = statement[..n].trim_end();
            let name = &before[before.rfind(|c: char| !ident_char(c)).map_or(0, |b| b + 1)..];
            let alias = head(statement[n + " as ".len()..].trim_start());
            if !name.is_empty() && !alias.is_empty() && alias != "_" {
                found.push((alias.to_string(), name.to_string()));
            }
        }
    }
    found
}

/// What a crate calls each of `names` by: the name, and every alias a `use … as` of any of its files gives it,
/// followed through an alias of an alias (a re-export renamed again).
fn called(names: &[&str], renames: &[(String, String)]) -> Vec<String> {
    let mut found: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    loop {
        let known = found.len();
        for (alias, name) in renames {
            let last = |n: &String| n.rsplit("::").next().unwrap_or(n).to_string();
            if found.iter().any(|f| last(f) == *name) && !found.contains(alias) {
                found.push(alias.clone());
            }
        }
        if found.len() == known {
            return found;
        }
    }
}

/// Where the function holding byte `at` of `code` starts: its last `fn ` before `at`.
fn function_start(code: &str, at: usize) -> usize {
    words(code, "fn").filter(|n| *n < at).last().unwrap_or(0)
}

/// The names the function holding byte `at` of `code` holds a JSON value in, up to `at`: a parameter typed `Value`,
/// and a `let` that types one or binds `json!(…)`, a `serde_json::` call or a `Value::`.
fn json_values(code: &str, at: usize) -> Vec<String> {
    let start = function_start(code, at);
    let mut found = Vec::new();
    if let Some(open) = code[start..at].find('(').map(|n| start + n + 1) {
        for parameter in call_args(code, open).split(',') {
            if let Some((name, kind)) = parameter.split_once(':')
                && kind.contains("Value")
            {
                found.push(name.trim().trim_start_matches("mut ").trim().to_string());
            }
        }
    }
    for n in words(&code[start..at], "let") {
        let statement = &code[start + n..at];
        let statement = &statement[..statement.find(';').unwrap_or(statement.len())];
        let rest = &statement["let".len()..];
        let name = head(rest.trim_start().trim_start_matches("mut ")).to_string();
        let (left, right) = rest.split_once('=').unwrap_or((rest, ""));
        let bound =
            right.contains("json!(") || right.contains("serde_json::") || right.contains("Value::");
        if !name.is_empty() && (left.contains("Value") || bound) {
            found.push(name);
        }
    }
    found
}

/// The nearest `let name` statement of the function holding byte `at` of `code` that ends before `at`: from its
/// `let` to its `;`.
fn binding<'a>(code: &'a str, at: usize, name: &str) -> Option<(usize, &'a str)> {
    let scope = function_start(code, at);
    let start = words(&code[scope..at], "let")
        .map(|n| scope + n)
        .filter(|n| {
            let rest = code[n + "let".len()..].trim_start();
            head(rest.trim_start_matches("mut ")) == name && code[*n..at].contains(';')
        })
        .last()?;
    let end = start + code[start..at].find(';')?;
    Some((start, &code[start..end]))
}

/// Each statement of the function holding byte `at` of `code`, before `at`, that writes into `name`: `write!(name`,
/// `writeln!(name` (`&mut name` too), `name.push_str(`, `name.push(` and `name +=`.
fn writes_into<'a>(code: &'a str, at: usize, name: &str) -> Vec<(usize, &'a str)> {
    let scope = function_start(code, at);
    let starts = [
        format!("write!({name}"),
        format!("write!(&mut {name}"),
        format!("writeln!({name}"),
        format!("writeln!(&mut {name}"),
        format!("{name}.push_str("),
        format!("{name}.push("),
        format!("{name} +="),
    ];
    let mut found = Vec::new();
    for start in &starts {
        for n in words(&code[scope..at], start) {
            let from = scope + n;
            let end = code[from..at].find(';').map_or(at, |e| from + e);
            found.push((from, &code[from..end]));
        }
    }
    found
}

/// The one name `argument` reads, when it is one (`&name`, `name.as_str()`, `*name`, `name.clone()`).
fn one_name(argument: &str) -> Option<&str> {
    let name = argument
        .trim()
        .trim_start_matches(['&', '*'])
        .trim_end_matches(".as_str()")
        .trim_end_matches(".as_ref()")
        .trim_end_matches(".clone()")
        .trim();
    (!name.is_empty()
        && name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(ident_char))
    .then_some(name)
}

/// One production file of a crate as the scan reads it.
struct Scan<'a> {
    name: &'a str,
    source: &'a str,
    lexed: Lexed,
    code: String,
}

impl<'a> Scan<'a> {
    fn of(name: &'a str, source: &'a str) -> Self {
        let lexed = Lexed::of(source);
        let code = lexed.production();
        Self {
            name,
            source,
            lexed,
            code,
        }
    }

    /// Why `text` (code, from byte `offset`) is escaped text, if it is: it calls one of `escapes`, an escaping
    /// method, reads a diagnostic's text, names an escaping path, formats with `{:?}` or writes a JSON value
    /// (`values`, the names its function holds one in) with `to_string`.
    fn escaped(
        &self,
        text: &str,
        offset: usize,
        escapes: &[String],
        values: &[String],
    ) -> Option<String> {
        if let Some(escape) = escapes.iter().find(|e| calls(text, e).next().is_some()) {
            return Some(format!("it reads `{escape}`"));
        }
        let after_dot = |at: usize| text[..at].ends_with('.');
        for method in METHODS {
            if words(text, method).any(after_dot) {
                return Some(format!("it reads `.{method}`"));
            }
        }
        for field in FIELDS {
            let read = words(text, field)
                .any(|at| after_dot(at) && !text[at + field.len()..].trim_start().starts_with('('));
            if read {
                return Some(format!("it reads a diagnostic's `.{field}`"));
            }
        }
        if let Some(path) = PATHS.iter().find(|p| words(text, p).next().is_some()) {
            return Some(format!("it reads `{path}`"));
        }
        for macro_name in FORMATTING {
            for at in words(text, macro_name) {
                if let Some(literal) = self.lexed.literal_after(offset + at)
                    && self.source[literal.start..literal.end].contains("?}")
                {
                    return Some("it formats with `{:?}`".to_string());
                }
            }
        }
        if words(text, "json!").next().is_some() && text.contains(".to_string()") {
            return Some("it writes a JSON value with `to_string`".to_string());
        }
        for name in values {
            if words(text, name).any(|at| text[at + name.len()..].starts_with(".to_string()")) {
                return Some(format!(
                    "it writes the JSON value `{name}` with `to_string`"
                ));
            }
        }
        None
    }

    /// Why what an entry point called at `call` reads (its arguments, `argument`, from `start`) is escaped, if it is:
    /// the argument itself, or, when it is one name, the `let` that binds it, followed through each `let` that binds it
    /// to another one name, and every write into each of those names.
    fn reads_escaped(
        &self,
        call: usize,
        start: usize,
        argument: &str,
        escapes: &[String],
    ) -> Option<String> {
        let code = &self.code;
        let values = json_values(code, call);
        if let Some(why) = self.escaped(argument, start, escapes, &values) {
            return Some(why);
        }
        let (mut name, mut at) = (one_name(argument)?, call);
        loop {
            if let Some(why) = writes_into(code, at, name)
                .into_iter()
                .find_map(|(w, write)| self.escaped(write, w, escapes, &values))
            {
                return Some(format!("`{name}` is written where {why}"));
            }
            let (bound_at, bound) = binding(code, at, name)?;
            if let Some(why) = self.escaped(bound, bound_at, escapes, &values) {
                return Some(format!("`{name}` is bound where {why}"));
            }
            // `let again = escaped;`: what `again` reads is what `escaped` was bound to, before this `let`.
            name = one_name(bound.split_once('=')?.1)?;
            at = bound_at;
        }
    }

    /// Every place this file hands escaped text to one of `entries`, or names `with_credentials_redacted`, one line
    /// each; `escapes` are the escapes by every name the crate calls them.
    fn found(&self, entries: &[String], escapes: &[String]) -> Vec<String> {
        let code = &self.code;
        let line_of = |at: usize| code[..at].matches('\n').count() + 1;
        let mut found: Vec<String> = words(code, "with_credentials_redacted")
            .map(|at| {
                format!(
                    "{}:{}: `with_credentials_redacted` masks a diagnostic's escaped text: mask each value raw",
                    self.name,
                    line_of(at)
                )
            })
            .collect();
        for entry in entries {
            for open in calls(code, entry) {
                let argument = call_args(code, open);
                if let Some(why) = self.reads_escaped(open, open, argument, escapes) {
                    found.push(format!(
                        "{}:{}: `{entry}(..)` reads escaped text: {why}",
                        self.name,
                        line_of(open)
                    ));
                }
            }
        }
        found
    }
}

/// Every place the production code of a crate's `files` (each by its name) hands escaped text to an entry point
/// that masks it, or names `with_credentials_redacted`, one line each.
pub(super) fn redaction_order(files: &BTreeMap<String, String>) -> Vec<String> {
    let scans: Vec<Scan> = files
        .iter()
        .map(|(name, source)| Scan::of(name, source))
        .collect();
    let renamed: Vec<(String, String)> = scans.iter().flat_map(|s| renames(&s.code)).collect();
    // The CLI's door is `redacted_printable` re-exported as `masked_line`: the alias stands for it.
    let entries = called(ENTRIES, &renamed);
    let escapes = called(ESCAPES, &renamed);
    scans
        .iter()
        .flat_map(|scan| scan.found(&entries, &escapes))
        .collect()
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
            let shown = src
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let production: BTreeMap<String, String> = texts
                .into_iter()
                .filter(|(name, _)| !tests.contains(name))
                .map(|(name, text)| (format!("{shown}/{name}"), text))
                .collect();
            read += production.len();
            found.extend(redaction_order(&production));
        }
    }
    assert!(read > 500, "the scan read {read} sources: crates/ moved");
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The planted file: each line marked `// found` must be found, and no other. `shown.rs` re-exports the door as the
/// CLI's `masked_line`, and `reexport.rs` renames it and an escape again, as one file of a crate can for another.
const PLANTED: &str = r#"
use crate::shown::masked_line;
use crate::reexport::{door, safe};
use specforge_common::remedy::printable as shown_safe;
use specforge_common::credential_shape::{redacted_printable as mask, holds_a_credential};

fn a(text: &str, entry: &Entry, d: Diagnostic, value: &Value) {
    let one = redacted_printable(&printable(text).to_string()); // found
    let two = credential_shape::redacted_printable(&format!("{}", specforge_common::remedy::printable(text))); // found
    let three = redacted_authority(&String::from(printable_lines(text))); // found
    let four = redacted_printable(&format!("'{:?}' is no host", text)); // found
    let five = redacted_printable(d.message.as_str()); // found
    let six = redacted_printable(&json_document(&entry.alias, false).unwrap()); // found
    let seven = redacted_printable(&remedy::command("specforge remove {}", &[text]).to_string()); // found
    let eight = d.with_credentials_redacted(); // found
    let nine = holds_a_credential(&place(&[(text, false)])); // found
    let ten = redacted_authority(&text.escape_default().to_string()); // found
    let eleven = redacted_printable(&display::code(text)); // found
    let twelve = redacted_printable(&format!("{:#?}", entry)); // found
    let thirteen = redacted_printable(&serde_json::to_string(&value).unwrap()); // found
    let fourteen = redacted_printable(&value.to_string()); // found
    let mut written = String::new();
    write!(written, "{} is no root", printable(text));
    let fifteen = redacted_printable(&written); // found
    let sixteen = redacted_command("specforge remove {}", &[&redacted_printable(text).to_string()]); // found
    let seventeen = specforge_common::package::invalid(&printable_json(text)); // found
    let eighteen = redacted_printable(Url::parse(text).unwrap().as_str()); // found
    let json = serde_json::json!({ "a": text });
    let nineteen = redacted_printable(&json.to_string()); // found
    let mut pushed = String::new();
    pushed.push_str(&printable(text).to_string());
    let twenty = redacted_printable(&pushed); // found
    let pretty = redacted_printable(&serde_json::to_string_pretty(&value).unwrap()); // found
    let bytes = redacted_printable(std::str::from_utf8(&serde_json::to_vec(value).unwrap()).unwrap()); // found
    let more = redacted_printable(std::str::from_utf8(&serde_json::to_vec_pretty(value).unwrap()).unwrap()); // found
    let writer = redacted_printable(&{ serde_json::to_writer(&mut sink, value).unwrap(); String::from_utf8(sink).unwrap() }); // found
    let unicode = redacted_printable(&text.escape_unicode().to_string()); // found
    let debug = redacted_printable(&text.escape_debug().to_string()); // found
    let suggested = redacted_printable(&d.suggestion.unwrap_or_default()); // found
    let helped = redacted_printable(&d.help.clone().unwrap_or_default()); // found
    let held = redacted_value(&{ let mut v = value.clone(); hold_printable(&mut v, &[]); v }); // found
    let valued = redacted_value(&serde_json::json!({ "a": printable(text).to_string() })); // found
    let commanded = holds_a_credential(&redacted_command("x {}", &[text]).to_string()); // found
    let redacted_again = redacted(&masked_line(text).to_string()); // found
    // A rename of an escape or of an entry point is that escape or entry point, in its file or re-exported.
    let renamed = redacted_printable(&shown_safe(text).to_string()); // found
    let masked = mask(&printable(text).to_string()); // found
    let reexported = door(&safe(text).to_string()); // found
    // A `let` that binds a name to another one name: what the first was bound to.
    let escaped = printable(text).to_string();
    let rebound = redacted_printable(&escaped); // found
    let again = escaped;
    let rebound_again = holds_a_credential(&again); // found
    let cloned = again.clone();
    let rebound_twice = redacted_printable(&cloned); // found
    // The CLI's door, imported and called by its path.
    let door_call = masked_line(&printable(text).to_string()); // found
    let path = crate::shown::masked_line(&format!("{:?}", text)); // found
    // Raw text through an entry point, or masked and then escaped: none is found.
    let fine = redacted_printable(text);
    let fine = printable(&redacted_printable(text).to_string());
    let raw = entry.alias.clone();
    let fine = redacted_printable(&raw);
    let fine = redacted_value(value);
    let fine = redacted_printable(&format!("{}/{}", entry.root, entry.path));
    let fine = redacted_command("specforge remove {}", &[text]);
    let fine = holds_a_credential(&why.to_string());
    let fine = redacted_printable(&retired.message());
    let mut kept = String::new();
    write!(kept, "{} is no root", text);
    let fine = redacted_printable(&kept);
    let fine = mask(&raw);
    let fine = shown_safe(&mask(text).to_string());
    let kept_again = raw;
    let fine = redacted_printable(&kept_again);
    let fine = masked_line(text);
    // Names that only hold an escape's name, and a method named like a free one: none is found.
    let printable_text = text;
    let fine = redacted_printable(&printable_text);
    let fine = redacted_printable(&subcommand(text));
    let fine = redacted_printable(&self.command(text));
    let fine = redacted_printable(&describe_printable_width(text));
    let message = text.to_string();
    let fine = redacted_printable(&message);
}

fn b(name: &str) {
    // `name` is this function's raw parameter: the `let name` of `a` binds another.
    let fine = redacted_printable(name);
}

// What the scan does not follow, each turned back into text by hand at its call, where a review reads it (with no
// `.to_string()` each fails to compile): none is found.
fn unseen(text: &str, door: &Door) {
    let wrapper = refused(&printable(text).to_string());
    let rebinds = relayed(printable(text).to_string());
    let hide = |t: &str| redacted_printable(t);
    let closure = hide(&printable(text).to_string());
    let iterated: Vec<_> = [printable(text).to_string()].iter().map(|s| redacted_printable(s)).collect();
    let passed: Vec<_> = [printable(text).to_string()].iter().map(|s| s.as_str()).map(redacted_printable).collect();
    let by_macro = masked!(&printable(text).to_string());
    let by_path = Door::show(door, &printable(text).to_string());
    let by_method = door.show(&printable(text).to_string());
}

fn refused(root: &str) -> Escaped {
    redacted_printable(&format!("registry '{root}' refused the call"))
}

fn relayed(message: String) -> Escaped {
    let kept = message;
    redacted_printable(&kept)
}

#[cfg(test)]
mod tests {
    fn quiet() {
        let in_a_test = redacted_printable(&printable("x").to_string());
        let d = d.with_credentials_redacted();
    }
}
"#;

/// The CLI's door, in another file: `redacted_printable` re-exported under the name the CLI calls it.
const SHOWN: &str = r#"
pub(crate) use specforge_common::credential_shape::redacted_printable as masked_line;
"#;

/// A file that renames the CLI's door and an escape again, for the files that import them.
const REEXPORT: &str = r#"
pub(crate) use crate::shown::masked_line as door;
pub(crate) use specforge_common::remedy::printable as safe;
"#;

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_redaction_order_scan_finds_every_escape_turned_back_into_text() {
    let files = BTreeMap::from([
        ("planted.rs".to_string(), PLANTED.to_string()),
        ("shown.rs".to_string(), SHOWN.to_string()),
        ("reexport.rs".to_string(), REEXPORT.to_string()),
    ]);
    let found = redaction_order(&files);
    let mut lines: Vec<usize> = found
        .iter()
        .map(|f| {
            assert!(f.starts_with("planted.rs:"), "{f}");
            f.split(':').nth(1).unwrap().parse().unwrap()
        })
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let marked: Vec<usize> = PLANTED
        .lines()
        .enumerate()
        .filter(|(_, line)| line.ends_with("// found"))
        .map(|(n, _)| n + 1)
        .collect();
    assert_eq!(lines, marked, "{}", found.join("\n"));
    // Every escape and every entry point the scan knows is planted, so a typo in one fails here.
    let tokens = ESCAPES
        .iter()
        .chain(METHODS)
        .chain(FIELDS)
        .chain(PATHS)
        .chain(ENTRIES);
    for token in tokens {
        assert!(
            PLANTED
                .lines()
                .any(|line| words(line, token).next().is_some() && line.ends_with("// found")),
            "no planted line found for `{token}`"
        );
    }
}
