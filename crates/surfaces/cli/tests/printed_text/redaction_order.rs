//! A value of `specforge.json` is redacted on its RAW text, then escaped, never the other way round (ADR 0230): once
//! text is escaped, the letter of a `\n` or the hex of a `\u202e` joins the run that follows it, so a token right
//! after an escaped character starts no run of its own and is shown whole. The rule [`redaction_order`] checks over
//! the production code of every crate (each read as Rust lexes it, [`Lexed`]), and its self-test.
//!
//! - `with_credentials_redacted`, which redacted a diagnostic's text after the diagnostic had escaped it, is gone, and
//!   no source names it.
//! - What a redaction (`redacted(`, `redacted_authority(`, `redacted_value(`, the door `redacted_printable(`,
//!   `holds_a_credential(`) reads is raw, and so is what a wrapper of one reads: a function of the same file that
//!   hands one of its parameters to a redaction (`said(code, message)`, `reported(text)`) is a redaction at that
//!   parameter. What either reads, its argument, the `let` of its function that binds it when it is one name, and every
//!   write into that name before the call (`write!(name, …)`, `name.push_str(…)`, `name += …`), calls no escape:
//!   `printable`, `json_document`, `remedy::command`, `escape_default`, `escape_debug`, the language server's
//!   `display::`, W204's `place`, a library that escapes as it writes (`serde_json::to_string`/`to_vec`/`to_writer`,
//!   `Url::parse`'s serialization), a JSON value's `to_string()` (`json!(…)`, or a name its function types or binds as
//!   a `Value`); formats nothing with `{:?}` or `{:#?}` (any `?}` placeholder of `format!`, `write!`, `writeln!`,
//!   `format_args!`); and reads no diagnostic's text (`.message`, `.suggestion`), which is escaped from the moment it
//!   is set.
//!
//! What the scan cannot see: an escape a library's `Display` does inside a value passed whole (`format!("…: {e}")`,
//! where `e` is serde's error, which quotes a string with `{:?}`, or the `url` crate's, which writes a URL
//! percent-encoded). Those are pinned end to end, not here: the registry tests read E067 for a wrong-typed member
//! (`a_wrong_typed_member_is_named_with_its_type_and_its_value_unquoted`) and a root after every escape
//! (`a_registries_root_masks_a_key_after_any_escape`, `a_key_after_any_escape_in_a_root_is_masked_in_r005_and_r004`),
//! and the CLI test `registry_text` reads them on every surface.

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

/// Why `text` (code, with its literals' text in `source` from `offset`) is escaped text, if it is; `values` are the
/// names its function holds a JSON value in.
fn escaped(
    text: &str,
    lexed: &Lexed,
    source: &str,
    offset: usize,
    values: &[String],
) -> Option<String> {
    if let Some(token) = ESCAPED.iter().find(|token| text.contains(**token)) {
        return Some(format!("it reads `{}`", token.trim_end_matches('(')));
    }
    for macro_call in FORMATTING {
        for (at, _) in text.match_indices(macro_call) {
            if !word_at(text, at, macro_call.trim_end_matches('(')) {
                continue;
            }
            if let Some(literal) = lexed.literal_after(offset + at)
                && source[literal.start..literal.end].contains("?}")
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

/// Why what a redaction reads at `start` of `code` (the text `argument`) is escaped, if it is: the argument itself,
/// the `let` that binds it when it is one name, or a write into that name before the call at `call`.
fn reads_escaped(
    code: &str,
    lexed: &Lexed,
    source: &str,
    call: usize,
    (start, argument): (usize, &str),
) -> Option<String> {
    let values = json_values(code, call);
    escaped(argument, lexed, source, start, &values).or_else(|| {
        let one = one_name(argument)?;
        let bound = binding(code, call, one)
            .and_then(|(at, bound)| escaped(bound, lexed, source, at, &values))
            .map(|why| format!("`{one}` is bound where {why}"));
        bound.or_else(|| {
            writes_into(code, call, one)
                .into_iter()
                .find_map(|(at, write)| {
                    escaped(write, lexed, source, at, &values)
                        .map(|why| format!("`{one}` is written where {why}"))
                })
        })
    })
}

/// Each function of `code` that hands one of its parameters to a redaction, as it is (no `let` binds that name
/// again before the call): its name and the parameter's place.
fn wrappers(code: &str) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    for call in REDACTIONS {
        for (at, _) in code.match_indices(call) {
            if code[..at].chars().next_back().is_some_and(ident_char) {
                continue;
            }
            let Some(one) = one_name(call_args(code, at + call.len())) else {
                continue;
            };
            if binding(code, at, one).is_some() {
                continue;
            }
            let start = function_start(code, at);
            if !code[start..].starts_with("fn ") {
                continue;
            }
            let name: String = code[start + "fn ".len()..]
                .chars()
                .take_while(|c| ident_char(*c))
                .collect();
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

/// Every place the production code of `source` (the file `name`) redacts escaped text, itself or through a wrapper of
/// the same file, or names `with_credentials_redacted`, one line each.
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
            let argument = (open, call_args(&code, open));
            if let Some(why) = reads_escaped(&code, &lexed, source, at, argument) {
                found.push(format!(
                    "{name}:{}: `{}..)` reads escaped text: {why}",
                    line_of(at),
                    call
                ));
            }
        }
    }
    for (wrapper, place) in wrappers(&code) {
        let call = format!("{wrapper}(");
        for (at, _) in code.match_indices(&call) {
            // A whole name, called: not its own `fn` line, not a longer name or a path's tail of another.
            if code[..at].chars().next_back().is_some_and(ident_char) || code[..at].ends_with("fn ")
            {
                continue;
            }
            let Some(&argument) = arguments(&code, at + call.len()).get(place) else {
                continue;
            };
            if let Some(why) = reads_escaped(&code, &lexed, source, at, argument) {
                found.push(format!(
                    "{name}:{}: `{call}..)` hands escaped text to a redaction: {why}",
                    line_of(at)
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
    let twelve = redacted(&format!("{:#?}", entry));
    let thirteen = redacted(&serde_json::to_string(&value).unwrap());
    let fourteen = redacted(&value.to_string());
    let mut written = String::new();
    write!(written, "{:?} is no root", text);
    let fifteen = redacted(&written);
    let sixteen = said(codes::E067, printable(text).into_owned());
    let seventeen = said(codes::E067, format!("'{text:?}'"));
    let eighteen = redacted_printable(Url::parse(text).unwrap().as_str());
    let json = serde_json::json!({ "a": text });
    let nineteen = redacted(&json.to_string());
    let mut pushed = String::new();
    pushed.push_str(&printable(text));
    let twenty = redacted(&pushed);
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
    let mut kept = String::new();
    write!(kept, "{} is no root", text);
    let fine = redacted(&kept);
}

fn b(name: &str) {
    // `name` is this function's raw parameter: the `let name` of `a` binds another.
    let fine = redacted_printable(name);
}

/// A wrapper: what it hands a redaction is its second parameter's text.
fn said(code: Code, message: String) -> Diagnostic {
    Diagnostic::new(code, redacted_printable(&message))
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
    let found = redaction_order("planted.rs", planted);
    let mut lines: Vec<usize> = found
        .iter()
        .map(|f| f.split(':').nth(1).unwrap().parse().unwrap())
        .collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        (3..=29)
            .filter(|n| ![5, 12, 19, 20, 25, 27, 28].contains(n))
            .collect::<Vec<usize>>(),
        "{}",
        found.join("\n")
    );
}
