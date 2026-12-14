//! No crate escapes text past common's doors (D-25, D-26(2)). Common's display door (`remedy::printable` and its
//! family, `command`, `printable_json`, `hold_printable`, a diagnostic's text) masks each credential on the raw text
//! before it writes an escape; its data door (`remedy::exact`, `exact_lines`, `json_document`, `exact_json`) escapes
//! without masking, each escape ending a token so a later display still masks. An escape written anywhere else masks
//! nothing, and its letters join the key after them (the `t` of `\t`, the `n` of `\n`), so no later mask finds it.
//!
//! Two checks hold that, and types hold the rest:
//! - clippy: `crates/clippy.toml`'s `disallowed-methods` names every escape Rust has (`str`, `char`, `u8` and `[u8]`'s
//!   `escape_*`, `std::ascii::escape_default`), as a method, a path call or a function value; only common's door
//!   functions carry an `#[expect]` of it (the gate's clippy row).
//! - this scan, over the production code of every crate under `crates/` but `specforge_common` and the blob inputs
//!   (each file read as Rust lexes it, [`Lexed`]; an item compiled only for tests left out): Debug's escape, a `{:?}`
//!   placeholder (`{:?}`, `{:#?}`, `{name:?}`, `{0:?}`, `{:>8?}`, `{:x?}`) in any macro's format literal, unless what
//!   it writes is shown to hold no text ([`Scan::no_text`]): Debug of a value that holds text writes that text escaped
//!   and masks nothing, whatever the value is (a field, a `for` binding, a pattern, a call's result, a struct). And
//!   serde_json's text writers inside a macro's arguments, JSON's quoting as a message's escape: clippy cannot name
//!   them, since the blob inputs and the crates below common write JSON with them (`crates/clippy.toml`).
//!
//! A name matches as a whole word, so `escape_debug_text(` is no escape and `{{:?}}` is no placeholder.

use super::lexed::{self, Lexed};
use super::{call_args, sources};
use std::collections::BTreeMap;

/// The crates whose source is a blob's input (D-05): a guest builds from them, and no change of this phase touches
/// them; what they write reaches a person only through the host's door (`remedy::hold_printable`).
const BLOB_INPUTS: &[&str] = &[
    "leaf/checks-kit",
    "leaf/protocol-types",
    "runtime/extension-sdk",
    "runtime/extension-sdk-macros",
];

/// The types that hold no text: what a binding typed with only these (and the wrappers below) shows with Debug.
const NO_TEXT_TYPES: &[&str] = &[
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "f32",
    "f64",
    "bool",
    "Duration",
    "Instant",
    "SystemTime",
];

/// What wraps a type without adding text to it.
const WRAPPERS: &[&str] = &[
    "Option", "Vec", "Box", "Rc", "Arc", "std", "time", "core", "mut",
];

/// What an expression ends with that is no text: a count, a length, a time, a truth.
const NO_TEXT_ENDINGS: &[&str] = &[
    ".len()",
    ".count()",
    ".elapsed()",
    ".as_secs()",
    ".as_millis()",
    ".as_secs_f64()",
    ".is_some()",
    ".is_none()",
    ".is_empty()",
];

/// serde_json's writers of JSON text: inside a macro's arguments, a quoting escape.
const SERDE_TEXT: &[&str] = &[
    "serde_json::to_string",
    "serde_json::to_string_pretty",
    "serde_json::to_vec",
    "serde_json::to_vec_pretty",
    "serde_json::to_writer",
    "serde_json::to_writer_pretty",
];

/// Whether `c` may stand in an identifier.
fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The identifier `text` starts with.
fn head(text: &str) -> &str {
    let end = text.find(|c: char| !ident_char(c)).unwrap_or(text.len());
    &text[..end]
}

/// Each place `name` stands in `code` as a whole word: not the tail of a longer name, nor the head of one.
fn words<'a>(code: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    code.match_indices(name)
        .map(|(at, _)| at)
        .filter(move |at| {
            !code[..*at].chars().next_back().is_some_and(ident_char)
                && !code[at + name.len()..]
                    .chars()
                    .next()
                    .is_some_and(ident_char)
        })
}

/// `args` split at each comma outside a bracket: each argument with its offset in `args`.
fn top_level(args: &str) -> Vec<(usize, &str)> {
    let (mut found, mut depth, mut from) = (Vec::new(), 0i64, 0);
    for (i, c) in args.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '<' if args[..i].ends_with(ident_char) => depth += 1,
            '>' if !args[..i].ends_with(['-', '=']) && depth > 0 => depth -= 1,
            ',' if depth == 0 => {
                found.push((from, &args[from..i]));
                from = i + 1;
            }
            _ => {}
        }
    }
    if !args[from..].trim().is_empty() {
        found.push((from, &args[from..]));
    }
    found
}

/// Whether `kind`, a type as written, holds no text: every name in it is one of [`NO_TEXT_TYPES`] or [`WRAPPERS`].
fn holds_no_text(kind: &str) -> bool {
    let names: Vec<&str> = kind
        .split(|c: char| !ident_char(c))
        .filter(|name| !name.is_empty())
        .collect();
    !names.is_empty()
        && names
            .iter()
            .all(|name| NO_TEXT_TYPES.contains(name) || WRAPPERS.contains(name))
}

/// Whether `expression`, as written, is no text: a number or a truth, or it ends in a count, a length, a time or a
/// truth ([`NO_TEXT_ENDINGS`]). A string literal is text the code wrote itself, so it holds no key.
fn no_text_value(expression: &str) -> bool {
    let expression = expression.trim().trim_start_matches(['&', '*']).trim();
    expression.starts_with(|c: char| c.is_ascii_digit())
        || ["true", "false"].contains(&expression)
        || ["\"", "r\"", "r#"]
            .iter()
            .any(|q| expression.starts_with(q))
        || NO_TEXT_ENDINGS.iter().any(|end| expression.ends_with(end))
}

/// The one name `argument` reads, when it is one (`name`, `&name`, `*name`, `name.clone()`).
fn one_name(argument: &str) -> Option<&str> {
    let name = argument
        .trim()
        .trim_start_matches(['&', '*'])
        .trim_end_matches(".clone()")
        .trim();
    (!name.is_empty()
        && name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(ident_char))
    .then_some(name)
}

/// One production file as the scan reads it.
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

    fn line_of(&self, at: usize) -> usize {
        self.code[..at].matches('\n').count() + 1
    }

    /// Whether what a `{:?}` writes is shown to hold no text: `written` is a number, a truth, a literal or a count
    /// ([`no_text_value`]), or one name whose last binding before byte `at` in its function is: a `let` typed with no
    /// text ([`holds_no_text`]) or bound to no text, else a parameter of the `fn` (or of a closure before `at`) typed
    /// with no text. The last binding decides: a parameter of text rebound to its count is a count. Everything else
    /// (a field, a call's result, a struct, a pattern's binding, a value of any other type) may hold text.
    fn no_text(&self, at: usize, written: &str) -> bool {
        if no_text_value(written) {
            return true;
        }
        let Some(name) = one_name(written) else {
            return false;
        };
        let code = &self.code;
        let start = words(code, "fn").filter(|n| *n < at).last().unwrap_or(0);
        let scope = &code[start..at];
        let bound = words(scope, "let")
            .filter(|n| {
                head(
                    scope[n + "let".len()..]
                        .trim_start()
                        .trim_start_matches("mut "),
                ) == name
            })
            .last();
        if let Some(bound) = bound {
            let statement = &scope[bound + "let".len()..];
            let statement = &statement[..statement.find(';').unwrap_or(statement.len())];
            let (left, right) = statement.split_once('=').unwrap_or((statement, ""));
            // The code is blanked: a literal's quotes stand, its text does not.
            return left
                .split_once(':')
                .is_some_and(|(_, kind)| holds_no_text(kind))
                || no_text_value(right);
        }
        let typed = |parameter: &str| {
            parameter.split_once(':').is_some_and(|(pattern, kind)| {
                pattern.trim().trim_start_matches("mut ").trim() == name && holds_no_text(kind)
            })
        };
        if let Some(open) = scope.find('(')
            && top_level(call_args(code, start + open + 1))
                .iter()
                .any(|(_, parameter)| typed(parameter))
        {
            return true;
        }
        scope
            .split('|')
            .skip(1)
            .step_by(2)
            .flat_map(|parameters| parameters.split(','))
            .any(typed)
    }

    /// Each Debug placeholder of the format literal in the macro call whose arguments start at `open`, and what it
    /// writes: its text and the offset it stands at.
    fn debug_arguments(&self, open: usize) -> Vec<(String, usize)> {
        let args = call_args(&self.code, open);
        let parts = top_level(args);
        let Some(index) = parts.iter().position(|(_, a)| {
            let a = a.trim_start();
            a.starts_with('"') || a.starts_with("r\"") || a.starts_with("r#")
        }) else {
            return Vec::new();
        };
        let Some(literal) = self.lexed.literal_after(open + parts[index].0) else {
            return Vec::new();
        };
        let format = &self.source[literal.start..literal.end];
        let after = &parts[index + 1..];
        let named = |name: &str| {
            after.iter().find_map(|(at, a)| {
                let (key, value) = a.split_once('=')?;
                (key.trim() == name && !value.starts_with('=')).then_some((open + at, value))
            })
        };
        let mut found = Vec::new();
        let (mut next, mut chars) = (0usize, format.char_indices().peekable());
        while let Some((i, c)) = chars.next() {
            if c == '}' && chars.peek().is_some_and(|(_, c)| *c == '}') {
                chars.next();
                continue;
            }
            if c != '{' {
                continue;
            }
            if chars.peek().is_some_and(|(_, c)| *c == '{') {
                chars.next();
                continue;
            }
            let Some(close) = format[i..].find('}') else {
                break;
            };
            let inside = &format[i + 1..i + close];
            let (argument, spec) = inside.split_once(':').unwrap_or((inside, ""));
            let argument = argument.trim();
            let (written, at) = if argument.is_empty() {
                next += 1;
                match after.get(next - 1) {
                    Some((at, a)) => (a.to_string(), open + at),
                    None => continue,
                }
            } else if let Ok(n) = argument.parse::<usize>() {
                match after.get(n) {
                    Some((at, a)) => (a.to_string(), open + at),
                    None => continue,
                }
            } else {
                match named(argument) {
                    Some((at, value)) => (value.to_string(), at),
                    None => (argument.to_string(), open + parts[index].0),
                }
            };
            if spec.ends_with('?') {
                found.push((written, at));
            }
        }
        found
    }

    /// Every place this file escapes text by itself, one line each.
    fn found(&self) -> Vec<String> {
        let code = &self.code;
        let mut found = Vec::new();
        for (bang, _) in code.match_indices("!(") {
            let name = &code[..bang];
            let name = &name[name.rfind(|c: char| !ident_char(c)).map_or(0, |n| n + 1)..];
            if name.is_empty() {
                continue;
            }
            for (written, at) in self.debug_arguments(bang + 2) {
                if !self.no_text(at, &written) {
                    found.push(format!(
                        "{}:{}: `{name}!` writes `{}` with Debug, whose escapes mask nothing and may hold text: write \
                         text through specforge_common::remedy::printable, or a value by its Display",
                        self.name,
                        self.line_of(at),
                        written.trim()
                    ));
                }
            }
            let args = call_args(code, bang + 2);
            for writer in SERDE_TEXT {
                for at in words(args, writer) {
                    found.push(format!(
                        "{}:{}: `{name}!` quotes JSON text by `{writer}`, an escape that masks nothing: write text \
                         through specforge_common::remedy::printable (or a JSON value through printable_json)",
                        self.name,
                        self.line_of(bang + 2 + at)
                    ));
                }
            }
        }
        found
    }
}

/// Every escape Rust has, which `crates/clippy.toml` names for every crate under `crates/`.
const ESCAPES: &[&str] = &[
    "str::escape_debug",
    "str::escape_default",
    "str::escape_unicode",
    "char::escape_debug",
    "char::escape_default",
    "char::escape_unicode",
    "u8::escape_ascii",
    "slice::escape_ascii",
    "std::ascii::escape_default",
];

/// Every place the production code of a crate's `files` (each by its name) escapes text by itself, one line each.
pub(super) fn own_escapes(files: &BTreeMap<String, String>) -> Vec<String> {
    files
        .iter()
        .flat_map(|(name, source)| Scan::of(name, source).found())
        .collect()
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn no_crate_escapes_text_past_common_s_doors() {
    let root = specforge_repo_root::repo_root();
    let mut found = Vec::new();
    let mut read = 0;
    for layer in std::fs::read_dir(root.join("crates")).unwrap() {
        let layer = layer.unwrap().path();
        if !layer.is_dir() {
            continue;
        }
        for krate in std::fs::read_dir(&layer).unwrap() {
            let krate = krate.unwrap().path();
            let src = krate.join("src");
            let named = krate
                .strip_prefix(root.join("crates"))
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            // common holds the doors; a blob input is no change of the host's.
            if !src.is_dir() || named == "kernel/common" || BLOB_INPUTS.contains(&named.as_str()) {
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
            found.extend(own_escapes(&production));
        }
    }
    assert!(read > 500, "the scan read {read} sources: crates/ moved");
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The planted file: each line marked `// found` must be found, and no other. The re-review-12 shapes (RR12-03's
/// M1 to M6 and M9; M7 and M8 are clippy's, `str::escape_debug` and `char::escape_default`) are found; RR12-08's two
/// correct functions and every earlier correct shape are not.
const PLANTED: &str = r#"
use specforge_common::credential_shape::holds_a_credential;
use specforge_common::remedy::printable;

fn escapes(text: &str, path: &Path, name: Option<&str>, names: &[String], owned: String, index: usize, peer: &Peer) {
    let d = format!("{text:?} is no root"); // found
    let e = format!("{:?} is no root", owned); // found
    let f = format!("{0:?} at {1}", path, index); // found
    let g = format!("{:#?}", names); // found
    let h = format!("{shown:?}", shown = &owned); // found
    let i = format!("name {:>12?}", name); // found
    let mut out = String::new();
    write!(out, "{} then {:?}", index, text); // found
    writeln!(out, "{text:?}"); // found
    println!("{owned:?}"); // found
    outln!(terminal, "registry {text:?} refused"); // found
    let n = panic!("{text:?} is no root"); // found
    let x = format!("{:x?}", owned); // found
    let m1 = format!("peer {:?} is refused", peer.name); // found
    let m5 = format!("{:?} is no root", path.display().to_string()); // found
    let m9 = format!("the name {} is refused", serde_json::to_string(text).unwrap_or_default()); // found
    let j1 = format!("{:?}", serde_json::to_string_pretty(&names)); // found
    let j2 = format!("{}", String::from_utf8_lossy(&serde_json::to_vec(&names).unwrap())); // found
    let j3 = format!("{}", String::from_utf8_lossy(&serde_json::to_vec_pretty(&names).unwrap())); // found
    let j4 = format!("{:?}", serde_json::to_writer(&mut out, &names)); // found
    let j5 = format!("{:?}", serde_json::to_writer_pretty(&mut out, &names)); // found
    let built = format!("a{text}");
    let k = format!("{built:?}"); // found
    let unknown = some_call(text);
    let u = format!("{unknown:?}"); // found
}

fn m2(globs: &[String]) -> String {
    let mut out = String::new();
    for glob in globs {
        out = format!("the glob {glob:?} names nothing"); // found
    }
    out
}

fn m3(prefix: &String) -> String {
    let mut out = String::new();
    for (what, part) in [("name's prefix", prefix)] {
        out = format!("the {what} {part:?} takes no separator"); // found
    }
    out
}

fn m4(read: Result<String, ()>) -> Result<String, String> {
    let text = read.map_err(|_| String::new())?;
    Err(format!("version {text:?} is not a SemVer version")) // found
}

fn m6(receipt: &Receipt) -> String {
    format!("its receipt describes another upload: {receipt:?}") // found
}

// What holds no text: none is found.
fn counts(text: &str, names: &[String], after: Duration, index: usize, flag: bool, ratio: Option<f64>) {
    let fine = format!("{} is no root", specforge_common::remedy::printable(text));
    let fine = format!("{text} at index {index:?}");
    let fine = format!("{:?} entries", names.len());
    let fine = format!("{{:?}} is a placeholder, {text}");
    let fine = format!("timed out after {after:?}, {flag:?}, {ratio:?}");
    let fine = format!("{:?} and {:?}", 3, true);
    let fine = escape_debug_text(text);
    let fine = self.escape_default_width(text);
    let fine = shown.escape_default;
    let count: u64 = 4;
    let fine = format!("{count:?}");
    let fine = serde_json::to_string(&names);
}

// RR12-08: a text parameter's name rebound to a count, and a literal the code wrote itself.
fn f1(names: &str) -> String {
    let names = names.len();
    format!("{names:?} names")
}

fn f2() -> String {
    let unit: &str = "seconds";
    format!("{unit:?}")
}

// What re-review 11 planted as correct code (RR11-08): none is found.
struct NetworkError {
    message: String,
    help: Option<String>,
}

fn place(root: &str) -> String {
    format!("registries[{root}]")
}

fn command(alias: &str) -> String {
    format!("login {alias}")
}

fn one(error: &NetworkError, root: &str, index: usize) {
    let a = printable(&error.message);
    let b = printable(&error.help.clone().unwrap_or_default());
    let c = printable(&place(root));
    let d = holds_a_credential(&command(root));
    let e = printable(&format!("{root} at index {:?}", index));
}

#[cfg(test)]
mod tests {
    fn quiet(text: &str) {
        let in_a_test = format!("{text:?}");
    }
}

#[cfg(any(test, feature = "testing"))]
pub mod testing {
    pub fn contract(error: &Error) {
        assert!(error.is_refused(), "a refusal: {error:?}");
    }
}
"#;

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_scan_finds_every_debug_of_text_and_json_quoting_and_no_correct_code() {
    let files = BTreeMap::from([("planted.rs".to_string(), PLANTED.to_string())]);
    let found = own_escapes(&files);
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
    // Every writer and every proof the scan knows is planted, so a typo in one fails here.
    for writer in SERDE_TEXT {
        assert!(
            PLANTED
                .lines()
                .any(|line| line.contains(&format!("{writer}(")) && line.ends_with("// found")),
            "no planted line found for `{writer}`"
        );
    }
    for kind in ["Duration", "usize", "bool", "f64", "u64"] {
        assert!(
            PLANTED
                .lines()
                .any(|line| words(line, kind).next().is_some()),
            "no planted binding of type `{kind}`"
        );
    }
}

/// Clippy names every escape Rust has for every crate under `crates/` (`crates/clippy.toml`, the nearest one above
/// each), each with a reason that names common's doors, and that file holds the workspace root's settings unchanged
/// (the guests and the tools read the root's).
#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn clippy_names_every_escape_for_every_host_crate_and_keeps_the_root_settings() {
    let root = specforge_repo_root::repo_root();
    let crates = std::fs::read_to_string(root.join("crates/clippy.toml")).unwrap();
    let workspace = std::fs::read_to_string(root.join("clippy.toml")).unwrap();
    let settings = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| {
                !line.starts_with(['#', ' ', ']'])
                    && line.contains(" = ")
                    && !line.starts_with("disallowed")
            })
            .map(str::to_string)
            .collect()
    };
    assert!(!settings(&workspace).is_empty(), "{workspace}");
    assert_eq!(settings(&crates), settings(&workspace));
    for escape in ESCAPES {
        let entry = crates
            .lines()
            .find(|line| line.contains(&format!("path = \"{escape}\"")))
            .unwrap_or_else(|| panic!("crates/clippy.toml names no {escape}"));
        assert!(
            entry.contains("specforge_common::remedy::printable")
                && entry.contains("remedy::exact"),
            "{entry}"
        );
    }
}
