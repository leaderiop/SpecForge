//! A value of `specforge.json` is redacted on its RAW text, then escaped, never the other way round (ADR 0230): once
//! text is escaped, the letter of a `\n` or the hex of a `\u202e` joins the run that follows it, so a token right
//! after an escaped character starts no run of its own and is shown whole. The rule [`redaction_order`] checks over
//! the production code of every crate (each file read as Rust lexes it, [`Lexed`], a crate's files together), and its
//! self-test.
//!
//! - `with_credentials_redacted`, which redacted a diagnostic's text after the diagnostic had escaped it, is gone, and
//!   no source names it.
//! - What a redaction (`redacted(`, `redacted_authority(`, `redacted_value(`, the door `redacted_printable(`,
//!   `holds_a_credential(`) reads is raw, and so is what a wrapper of one reads: a function of the crate that hands
//!   one of its parameters to a redaction or to another wrapper (`said(code, message)`, `reported(text)`, the CLI's
//!   `shown::masked_line(text)`) is a redaction at that parameter, in its own file and in every other file of the
//!   crate that defines no function of that name (it calls the wrapper by a `use`, a glob or a path, or under a
//!   `use … as` alias). What either reads, its argument, the `let`
//!   that binds it when it is one name, followed through every `let` that binds that name to another one name (or
//!   its `clone()`), and every write into those names before the call (`write!(name, …)`, `name.push_str(…)`,
//!   `name += …`), calls no escape: `printable`, `json_document`, `remedy::command`, `escape_default`,
//!   `escape_debug`, `escape_unicode`, the language server's `display::`, W204's `place`, a library that escapes as
//!   it writes (`serde_json::to_string`/`to_string_pretty`/`to_vec`/`to_vec_pretty`/`to_writer`, `Url::parse`'s
//!   serialization), a JSON value's `to_string()` (`json!(…)`, or a name its function types or binds as a `Value`);
//!   formats nothing with `{:?}` or `{:#?}` (any `?}` placeholder of `format!`, `write!`, `writeln!`,
//!   `format_args!`); and reads no diagnostic's text (`.message`, `.suggestion`), which is escaped from the moment it
//!   is set. A name a file's `use … as …` gives a redaction or an escape (`use remedy::printable as shown;`) is that
//!   redaction or escape.
//!
//! What the scan cannot see: an escape a library's `Display` does inside a value passed whole (`format!("…: {e}")`,
//! where `e` is serde's error, which quotes a string with `{:?}`, or the `url` crate's, which writes a URL
//! percent-encoded). Those are pinned end to end, not here: the registry tests read E067 for a wrong-typed member
//! (`a_wrong_typed_member_is_named_with_its_type_and_its_value_unquoted`) and a root after every escape
//! (`a_registries_root_masks_a_key_after_any_escape`, `a_key_after_any_escape_in_a_root_is_masked_in_r005_and_r004`),
//! and the CLI test `registry_keys` reads them through every command that names a registry, human and JSON, and over
//! MCP.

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
    // A library that escapes as it writes: JSON's `\n` and `\u202e`, a URL's percent-escapes.
    "to_string(&",
    "to_string_pretty(",
    "to_vec(",
    "to_vec_pretty(",
    "to_writer(",
    "Url::parse(",
];

/// The macros whose literal formats its arguments: a `?}` placeholder in one writes a value with `{:?}`'s escapes.
const FORMATTING: &[&str] = &["format!(", "write!(", "writeln!(", "format_args!("];

/// Whether `c` may stand in an identifier.
fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `code` holds `name` as a whole word at `at`.
fn word_at(code: &str, at: usize, name: &str) -> bool {
    !code[..at].chars().next_back().is_some_and(ident_char)
        && !code[at + name.len()..]
            .chars()
            .next()
            .is_some_and(ident_char)
}

/// Whether `text` holds the escape `token`; a diagnostic's field (`.message`) only as that field, never a method of
/// the same name (`retired.message()`, raw text a function builds).
fn holds(text: &str, token: &str) -> bool {
    if !token.starts_with('.') {
        return text.contains(token);
    }
    text.match_indices(token)
        .any(|(at, _)| !text[at + token.len()..].starts_with(|c: char| ident_char(c) || c == '('))
}

/// The identifier `token` starts with (`command` of `command(`, `Url` of `Url::parse(`).
fn head(token: &str) -> &str {
    let end = token.find(|c: char| !ident_char(c)).unwrap_or(token.len());
    &token[..end]
}

/// Each `use … as …` of `code` (`use a::printable as shown;`, `use a::{redacted as mask, b}`): the alias and the
/// name it stands for.
fn renames(code: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (at, _) in code.match_indices("use ") {
        if code[..at].chars().next_back().is_some_and(ident_char) {
            continue;
        }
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

/// Each whole-word place of `token` (a name and what follows it, `mask(`) in `code`: not the tail of a longer name.
fn calls_of<'a>(code: &'a str, token: &'a str) -> impl Iterator<Item = usize> + 'a {
    code.match_indices(token)
        .map(|(at, _)| at)
        .filter(move |at| !code[..*at].chars().next_back().is_some_and(ident_char))
}

/// A function that hands its parameter at `place` (or, for a redaction, its whole argument) to a redaction: what a
/// call of it reads is raw text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sink {
    /// Its name and `(`, as a call writes it.
    call: String,
    /// The parameter it redacts; `None` for a redaction itself, which redacts all it reads.
    place: Option<usize>,
}

/// One production file of a crate as the scan reads it.
struct Scan<'a> {
    name: &'a str,
    source: &'a str,
    lexed: Lexed,
    code: String,
    /// Each alias its `use` lines give, and the name it stands for.
    renames: Vec<(String, String)>,
}

impl<'a> Scan<'a> {
    fn of(name: &'a str, source: &'a str) -> Self {
        let lexed = Lexed::of(source);
        let code = lexed.production();
        let renames = renames(&code);
        Self {
            name,
            source,
            lexed,
            code,
            renames,
        }
    }

    /// The name `name` is called by in this file: an alias its `use` lines give it, else itself.
    fn called(&self, name: &str) -> Vec<String> {
        let mut names = vec![name.to_string()];
        names.extend(
            self.renames
                .iter()
                .filter(|(_, of)| of == name)
                .map(|(alias, _)| alias.clone()),
        );
        names
    }

    /// The redactions this file calls: each of [`REDACTIONS`] by its name or an alias of it.
    fn redactions(&self) -> Vec<Sink> {
        REDACTIONS
            .iter()
            .flat_map(|token| {
                let rest = &token[head(token).len()..];
                self.called(head(token)).into_iter().map(move |name| Sink {
                    call: format!("{name}{rest}"),
                    place: None,
                })
            })
            .collect()
    }

    /// Whether this file reaches `wrapper`, defined in the file `home`: it is that file, or it defines no function of
    /// that name of its own, so a call of the name is the crate's wrapper (imported by a `use`, a glob such as
    /// `use super::*`, or called by its path, `shown::masked_line(`).
    fn reaches(&self, wrapper: &str, home: &str) -> bool {
        let own = format!("fn {wrapper}(");
        home == self.name || calls_of(&self.code, &own).next().is_none()
    }

    /// The calls this file makes that redact what they read: the redactions, and each wrapper of the crate (`wrappers`:
    /// its name, the parameter it redacts and its file) the file reaches, by its name or an alias.
    fn sinks(&self, wrappers: &[(String, usize, String)]) -> Vec<Sink> {
        let mut sinks = self.redactions();
        for (wrapper, place, home) in wrappers {
            if self.reaches(wrapper, home) {
                for name in self.called(wrapper) {
                    let sink = Sink {
                        call: format!("{name}("),
                        place: Some(*place),
                    };
                    if !sinks.contains(&sink) {
                        sinks.push(sink);
                    }
                }
            }
        }
        sinks
    }

    /// What a call of `sink` whose name starts at `at` reads: all its arguments for a redaction, the one at its place
    /// for a wrapper.
    fn argument(&self, sink: &Sink, at: usize) -> Option<(usize, &str)> {
        let open = at + sink.call.len();
        match sink.place {
            None => Some((open, call_args(&self.code, open))),
            Some(place) => arguments(&self.code, open).get(place).copied(),
        }
    }

    /// Each function of this file that hands one of its parameters to one of `sinks` as it is (no `let` binds that
    /// name again before the call): its name and the parameter's place.
    fn wrappers(&self, sinks: &[Sink]) -> Vec<(String, usize)> {
        let code = &self.code;
        let mut found = Vec::new();
        for sink in sinks {
            for at in calls_of(code, &sink.call) {
                if code[..at].ends_with("fn ") {
                    continue;
                }
                let Some(one) = self.argument(sink, at).and_then(|(_, a)| one_name(a)) else {
                    continue;
                };
                if binding(code, at, one).is_some() {
                    continue;
                }
                let start = function_start(code, at);
                if !code[start..].starts_with("fn ") {
                    continue;
                }
                let name = head(&code[start + "fn ".len()..]).to_string();
                if let Some(place) = parameters(code, start).iter().position(|p| p == one)
                    && !name.is_empty()
                    && !found.contains(&(name.clone(), place))
                {
                    found.push((name, place));
                }
            }
        }
        found
    }

    /// The escapes this file names: each of [`ESCAPED`], as a substring, and each alias its `use` lines give one (by
    /// the name it stands for), as a whole word.
    fn aliased_escapes(&self) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for (alias, name) in &self.renames {
            for token in ESCAPED.iter().filter(|t| !t.starts_with('.')) {
                if head(token) == name {
                    found.push((format!("{alias}{}", &token[name.len()..]), name.clone()));
                }
            }
        }
        found
    }

    /// Why `text` (code, from byte `offset`) is escaped text, if it is; `values` are the names its function holds a
    /// JSON value in.
    fn escaped(&self, text: &str, offset: usize, values: &[String]) -> Option<String> {
        if let Some(token) = ESCAPED.iter().find(|token| holds(text, token)) {
            return Some(format!("it reads `{}`", token.trim_end_matches('(')));
        }
        for (token, name) in self.aliased_escapes() {
            if calls_of(text, &token).next().is_some() {
                return Some(format!(
                    "it reads `{name}` as `{}`",
                    token.trim_end_matches('(')
                ));
            }
        }
        for macro_call in FORMATTING {
            for (at, _) in text.match_indices(macro_call) {
                if !word_at(text, at, macro_call.trim_end_matches('(')) {
                    continue;
                }
                if let Some(literal) = self.lexed.literal_after(offset + at)
                    && self.source[literal.start..literal.end].contains("?}")
                {
                    return Some("it formats with `{:?}`".to_string());
                }
            }
        }
        if text.contains("json!(") && text.contains(".to_string()") {
            return Some("it writes a JSON value with `to_string`".to_string());
        }
        for name in values {
            let call = format!("{name}.to_string()");
            if text
                .match_indices(&call)
                .any(|(at, _)| word_at(text, at, name))
            {
                return Some(format!(
                    "it writes the JSON value `{name}` with `to_string`"
                ));
            }
        }
        None
    }

    /// Why what a call at `call` reads (the text `argument`, from `start`) is escaped, if it is: the argument itself,
    /// or, when it is one name, the `let` that binds it, followed through each `let` that binds it to another one name,
    /// and every write into each of those names before its binding is read.
    fn reads_escaped(&self, call: usize, (start, argument): (usize, &str)) -> Option<String> {
        let code = &self.code;
        let values = json_values(code, call);
        if let Some(why) = self.escaped(argument, start, &values) {
            return Some(why);
        }
        let (mut name, mut at) = (one_name(argument)?, call);
        loop {
            if let Some(why) = writes_into(code, at, name)
                .into_iter()
                .find_map(|(w, write)| self.escaped(write, w, &values))
            {
                return Some(format!("`{name}` is written where {why}"));
            }
            let (bound_at, bound) = binding(code, at, name)?;
            if let Some(why) = self.escaped(bound, bound_at, &values) {
                return Some(format!("`{name}` is bound where {why}"));
            }
            // `let again = escaped;`: what `again` reads is what `escaped` was bound to, before this `let`.
            name = one_name(bound.split_once('=')?.1)?;
            at = bound_at;
        }
    }

    /// Every place this file redacts escaped text, through one of `sinks`, or names `with_credentials_redacted`, one
    /// line each.
    fn found(&self, sinks: &[Sink]) -> Vec<String> {
        let code = &self.code;
        let line_of = |at: usize| code[..at].matches('\n').count() + 1;
        let mut found = Vec::new();
        for (at, _) in code.match_indices("with_credentials_redacted") {
            found.push(format!(
                "{}:{}: `with_credentials_redacted` redacts a diagnostic's escaped text: redact each value raw",
                self.name,
                line_of(at)
            ));
        }
        for sink in sinks {
            for at in calls_of(code, &sink.call) {
                // A call: not its own `fn` line.
                if code[..at].ends_with("fn ") {
                    continue;
                }
                let Some(argument) = self.argument(sink, at) else {
                    continue;
                };
                if let Some(why) = self.reads_escaped(at, argument) {
                    let does = if sink.place.is_none() {
                        "reads escaped text"
                    } else {
                        "hands escaped text to a redaction"
                    };
                    found.push(format!(
                        "{}:{}: `{}..)` {does}: {why}",
                        self.name,
                        line_of(at),
                        sink.call
                    ));
                }
            }
        }
        found
    }
}

/// Where the function holding byte `at` of `code` starts: its last `fn ` before `at`.
fn function_start(code: &str, at: usize) -> usize {
    code[..at]
        .match_indices("fn ")
        .filter(|(n, _)| !code[..*n].chars().next_back().is_some_and(ident_char))
        .map(|(n, _)| n)
        .last()
        .unwrap_or(0)
}

/// The arguments of a call whose `(` ends at `open`, split at its top-level commas, each with its offset in `code`.
fn arguments(code: &str, open: usize) -> Vec<(usize, &str)> {
    let all = call_args(code, open);
    let mut found = Vec::new();
    let (mut depth, mut start) = (0i64, 0);
    for (i, c) in all.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                found.push((open + start, &all[start..i]));
                start = i + 1;
            }
            _ => {}
        }
    }
    if !all[start..].trim().is_empty() {
        found.push((open + start, &all[start..]));
    }
    found
}

/// The parameters of the function that starts at `start` (its `fn `), by name, in order (`self` left out).
fn parameters(code: &str, start: usize) -> Vec<String> {
    let Some(open) = code[start..].find('(').map(|n| start + n + 1) else {
        return Vec::new();
    };
    arguments(code, open)
        .into_iter()
        .filter_map(|(_, parameter)| {
            let (name, _) = parameter.split_once(':')?;
            let name = name.trim().trim_start_matches("mut ").trim();
            (name.chars().all(ident_char) && !name.is_empty()).then(|| name.to_string())
        })
        .collect()
}

/// The names the function holding byte `at` of `code` holds a JSON value in, up to `at`: a parameter typed `Value`,
/// and a `let` that types one or binds `json!(…)`, a `serde_json::` call or a `Value::`.
fn json_values(code: &str, at: usize) -> Vec<String> {
    let start = function_start(code, at);
    let mut found = Vec::new();
    if let Some(open) = code[start..at].find('(').map(|n| start + n + 1) {
        for (_, parameter) in arguments(code, open) {
            if let Some((name, kind)) = parameter.split_once(':')
                && kind.contains("Value")
            {
                found.push(name.trim().trim_start_matches("mut ").trim().to_string());
            }
        }
    }
    for (n, _) in code[start..at].match_indices("let ") {
        let statement = &code[start + n..at];
        let statement = &statement[..statement.find(';').unwrap_or(statement.len())];
        let name: String = statement["let ".len()..]
            .trim_start()
            .trim_start_matches("mut ")
            .chars()
            .take_while(|c| ident_char(*c))
            .collect();
        let rest = &statement["let ".len()..];
        let typed = rest
            .split_once('=')
            .map_or(rest, |(left, _)| left)
            .contains("Value");
        let bound = rest.split_once('=').is_some_and(|(_, right)| {
            right.contains("json!(") || right.contains("serde_json::") || right.contains("Value::")
        });
        if !name.is_empty() && (typed || bound) {
            found.push(name);
        }
    }
    found
}

/// The nearest `let name` statement that ends before byte `at` of `code`: from its `let` to its `;`.
fn binding<'a>(code: &'a str, at: usize, name: &str) -> Option<(usize, &'a str)> {
    let needle = format!("let {name}");
    // Only the function the call is in binds what it reads: a `let` of the same name in another one does not.
    let scope = function_start(code, at);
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
        for (n, _) in code[scope..at].match_indices(start.as_str()) {
            let from = scope + n;
            if code[..from].chars().next_back().is_some_and(ident_char) {
                continue;
            }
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

/// Every place the production code of a crate's `files` (each by its name) redacts escaped text, itself or through
/// a wrapper of the crate, or names `with_credentials_redacted`, one line each. A wrapper is found to a fixed point:
/// a function that hands its parameter to another wrapper is one too.
pub(super) fn redaction_order(files: &BTreeMap<String, String>) -> Vec<String> {
    let scans: Vec<Scan> = files
        .iter()
        .map(|(name, source)| Scan::of(name, source))
        .collect();
    let mut wrappers: Vec<(String, usize, String)> = Vec::new();
    loop {
        let known = wrappers.len();
        for scan in &scans {
            for (name, place) in scan.wrappers(&scan.sinks(&wrappers)) {
                let builtin = REDACTIONS.contains(&format!("{name}(").as_str());
                let wrapper = (name, place, scan.name.to_string());
                if !builtin && !wrappers.contains(&wrapper) {
                    wrappers.push(wrapper);
                }
            }
        }
        if wrappers.len() == known {
            break;
        }
    }
    scans
        .iter()
        .flat_map(|scan| scan.found(&scan.sinks(&wrappers)))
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

/// The planted file: each line marked `// found` must be found, and no other. `shown.rs` (below) defines the CLI's
/// door `masked_line`, a wrapper this file calls across the crate.
const PLANTED: &str = r#"
use crate::shown::masked_line;
use specforge_common::remedy::printable as shown_safe;
use specforge_common::credential_shape::{redacted as mask, holds_a_credential};

fn a(text: &str, entry: &Entry, d: Diagnostic, value: &Value) {
    let one = redacted(&printable(text)); // found
    let two = credential_shape::redacted(&specforge_common::remedy::printable(text)); // found
    let escaped = printable(text);
    let three = redacted(&escaped); // found
    let four = redacted(&format!("'{:?}' is no host", text)); // found
    let five = redacted(&d.message); // found
    let six = redacted_printable(&json_document(&entry.alias, false).unwrap()); // found
    let seven = redacted(&command("specforge remove {}", &[text])); // found
    let eight = d.with_credentials_redacted(); // found
    let quoted = place(&[(text, false)]);
    let nine = holds_a_credential(quoted.as_str()); // found
    let ten = redacted_authority(&text.escape_default().to_string()); // found
    let eleven = redacted(&display::code(text)); // found
    let twelve = redacted(&format!("{:#?}", entry)); // found
    let thirteen = redacted(&serde_json::to_string(&value).unwrap()); // found
    let fourteen = redacted(&value.to_string()); // found
    let mut written = String::new();
    write!(written, "{:?} is no root", text);
    let fifteen = redacted(&written); // found
    let sixteen = said(codes::E067, printable(text).into_owned()); // found
    let seventeen = said(codes::E067, format!("'{text:?}'")); // found
    let eighteen = redacted_printable(Url::parse(text).unwrap().as_str()); // found
    let json = serde_json::json!({ "a": text });
    let nineteen = redacted(&json.to_string()); // found
    let mut pushed = String::new();
    pushed.push_str(&printable(text));
    let twenty = redacted(&pushed); // found
    let pretty = redacted(&serde_json::to_string_pretty(&value).unwrap()); // found
    let bytes = redacted(std::str::from_utf8(&serde_json::to_vec(value).unwrap()).unwrap()); // found
    let more = redacted(std::str::from_utf8(&serde_json::to_vec_pretty(value).unwrap()).unwrap()); // found
    let writer = redacted(&{ serde_json::to_writer(&mut sink, value).unwrap(); String::from_utf8(sink).unwrap() }); // found
    let unicode = redacted(&text.escape_unicode().to_string()); // found
    let debug = redacted(&text.escape_debug().to_string()); // found
    let suggested = redacted(&d.suggestion.unwrap_or_default()); // found
    let placed = redacted(&place(&[(text, false)])); // found
    let valued = redacted_value(&serde_json::json!({ "a": printable(text) })); // found
    // A rename of an escape or of a redaction is that escape or redaction.
    let renamed = redacted(&shown_safe(text)); // found
    let masked = mask(&printable(text)); // found
    // A `let` that binds a name to another one: what the first was bound to.
    let again = escaped;
    let rebound = redacted(&again); // found
    let cloned = again.clone();
    let rebound_twice = holds_a_credential(&cloned); // found
    // A wrapper of another file, imported, and one called by its path.
    let door = masked_line(&printable(text)); // found
    let path = crate::shown::masked_line(&format!("{:?}", text)); // found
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
    let fine = said(codes::E067, format!("'{text}' is no root"));
    let fine = said(printable(text), format!("'{text}'"));
    let fine = redacted(&why.to_string());
    let fine = said(codes::E028, retired.message());
    let mut kept = String::new();
    write!(kept, "{} is no root", text);
    let fine = redacted(&kept);
    let fine = mask(&raw);
    let fine = shown_safe(&mask(text));
    let kept_again = raw;
    let fine = redacted(&kept_again);
    let fine = masked_line(text);
    let fine = unmasked_line(&printable(text));
}

fn b(name: &str) {
    // `name` is this function's raw parameter: the `let name` of `a` binds another.
    let fine = redacted_printable(name);
}

/// A wrapper: what it hands a redaction is its second parameter's text.
fn said(code: Code, message: String) -> Diagnostic {
    Diagnostic::new(code, redacted_printable(&message))
}

/// A wrapper of a wrapper: what it hands `said` at its place is its parameter's text.
fn told(message: String) -> Diagnostic {
    said(codes::E067, message)
}

fn c(text: &str) {
    let relayed = told(printable(text).into_owned()); // found
}

#[cfg(test)]
mod tests {
    fn quiet() {
        let in_a_test = redacted(&printable("x"));
        let d = d.with_credentials_redacted();
        let also = said(codes::E067, printable("x").into_owned());
    }
}
"#;

/// The CLI's door, in another file: a wrapper of `redacted_printable` at its one parameter.
const SHOWN: &str = r#"
pub(crate) fn masked_line(text: &str) -> String {
    specforge_common::credential_shape::redacted_printable(text)
}

/// Not a wrapper: its calls are not read.
pub(crate) fn unmasked_line(text: &str) -> String {
    text.to_string()
}
"#;

/// A file with a function of its own named like the door, which redacts nothing: its calls are its own, not read.
const OWN: &str = r#"
fn masked_line(text: &str) -> String {
    text.to_uppercase()
}

fn d(text: &str) {
    let fine = masked_line(&printable(text));
}
"#;

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_redaction_order_scan_finds_every_way_to_redact_escaped_text() {
    let files = BTreeMap::from([
        ("planted.rs".to_string(), PLANTED.to_string()),
        ("shown.rs".to_string(), SHOWN.to_string()),
        ("own.rs".to_string(), OWN.to_string()),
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
    let marked: Vec<usize> = PLANTED
        .lines()
        .enumerate()
        .filter(|(_, line)| line.ends_with("// found"))
        .map(|(n, _)| n + 1)
        .collect();
    assert_eq!(lines, marked, "{}", found.join("\n"));
    // Every escape and every redaction the scan knows is planted, so a typo in one fails here.
    for token in ESCAPED.iter().chain(REDACTIONS) {
        assert!(
            PLANTED
                .lines()
                .any(|line| line.contains(token) && line.ends_with("// found")),
            "no planted line found for `{token}`"
        );
    }
}
