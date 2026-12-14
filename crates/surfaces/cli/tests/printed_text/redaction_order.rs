//! Display escapes always mask (D-25, D-26): every display escape of `specforge_common` (`remedy::printable` and its
//! family, `command`, `printable_json`, `hold_printable`, a diagnostic's text) masks each credential on the raw text
//! before it writes an escape, inside itself, through common's one mask. Once escaped, the letter of a `\n` or the hex
//! of a `\u{202e}` would join the run after it, so a key right after an escaped character would start no token and a
//! later mask would miss it; since the mask is the escape's own first step, masking what an escape wrote finds nothing
//! more, and no order a caller takes (escaped text turned back by `to_string()` and masked again, a wrapper, a closure,
//! a macro) shows a key. The language server's escapes (`display::code`, `text`, `prose`, `fenced`, `link_target`,
//! `held_lines`) and the CLI's (`shown::held`, `text`, `line`, `message`, `json`) are common's, called. Data a
//! program acts on goes through common's data door (`remedy::exact`, `exact_lines`, `json_document`, `exact_json`),
//! which never masks.
//!
//! What types cannot see, [`own_escapes`] checks over the production code of every crate but `specforge_common` (each
//! file read as Rust lexes it, [`Lexed`]): no function escapes text by itself, past common's masking escape.
//!
//! - Rust's own escapes, called after `.` (`escape_default`, `escape_debug`, `escape_unicode`), on text or a character.
//! - Debug's escapes: a `{:?}` placeholder (`{:?}`, `{:#?}`, `{name:?}`, `{0:?}`, `{:>8?}`) in a macro's format literal
//!   whose argument is text: a name its function types with `str`, `String`, `Path`, `PathBuf`, `OsStr` or `OsString`
//!   (a parameter, a closure's parameter or a `let`, alone or inside another type: `Option<&str>`, `Vec<String>`), or
//!   binds to text (`format!`, a string literal, `String::from`, `.to_string()`, `.to_owned()`). Debug writes the text
//!   escaped and masks nothing; the argument goes through `specforge_common::remedy::printable` instead.
//!
//! A name matches as a whole word: `.escape_default_width(`, `escape_debug_text(` and a field named `escape_default` are
//! none of Rust's escapes. A `{:?}` of what a function types otherwise (an index, a count, an error, a `SettingValue`)
//! is Debug of no text, and is no escape of text.

use super::lexed::{self, Lexed};
use super::{call_args, sources};
use std::collections::BTreeMap;

/// Rust's own escapes, called after `.`: none masks.
const METHODS: &[&str] = &["escape_default", "escape_debug", "escape_unicode"];

/// The types that hold text, by their whole name in a type.
const TEXT_TYPES: &[&str] = &["str", "String", "Path", "PathBuf", "OsStr", "OsString"];

/// What a `let` binds to text, read on its right side.
const TEXT_VALUES: &[&str] = &[
    "format!(",
    "String::from(",
    "String::new(",
    ".to_string()",
    ".to_owned()",
    ".into_owned()",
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

/// Whether `kind`, a type as written, holds text: one of [`TEXT_TYPES`] as a whole word in it.
fn holds_text(kind: &str) -> bool {
    TEXT_TYPES.iter().any(|t| words(kind, t).next().is_some())
}

/// The one name `argument` reads, when it is one (`name`, `&name`, `*name`, `name.as_str()`, `name.clone()`).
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

    /// Whether the function holding byte `at` gives `name` text: a parameter (of the `fn`, or of a closure before
    /// `at`) typed with text, or the last `let name` before `at`, typed with text or bound to text.
    fn is_text(&self, at: usize, name: &str) -> bool {
        let code = &self.code;
        let start = words(code, "fn").filter(|n| *n < at).last().unwrap_or(0);
        let scope = &code[start..at];
        let typed = |parameter: &str| {
            parameter.split_once(':').is_some_and(|(pattern, kind)| {
                pattern.trim().trim_start_matches("mut ").trim() == name && holds_text(kind)
            })
        };
        if let Some(open) = scope.find('(')
            && top_level(call_args(code, start + open + 1))
                .iter()
                .any(|(_, parameter)| typed(parameter))
        {
            return true;
        }
        let closure = scope.split('|').skip(1).step_by(2);
        if closure
            .flat_map(|parameters| parameters.split(','))
            .any(typed)
        {
            return true;
        }
        let Some(bound) = words(scope, "let")
            .filter(|n| {
                head(
                    scope[n + "let".len()..]
                        .trim_start()
                        .trim_start_matches("mut "),
                ) == name
            })
            .last()
        else {
            return false;
        };
        let statement = &scope[bound + "let".len()..];
        let statement = &statement[..statement.find(';').unwrap_or(statement.len())];
        let (left, right) = statement.split_once('=').unwrap_or((statement, ""));
        let right = right.trim_start();
        let literal = ["\"", "r\"", "r#"].iter().any(|q| right.starts_with(q));
        left.split_once(':')
            .is_some_and(|(_, kind)| holds_text(kind))
            || TEXT_VALUES.iter().any(|v| right.contains(v))
            || literal
    }

    /// Each `{…?}` placeholder of the format literal in the macro call whose arguments `args` start at `open`, and
    /// the argument it writes, when that is one name: its text and the offset it stands at.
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
        for method in METHODS {
            for at in words(code, method) {
                let after_dot = code[..at].trim_end().ends_with('.');
                let called = code[at + method.len()..].trim_start().starts_with('(');
                if after_dot && called {
                    found.push(format!(
                        "{}:{}: `.{method}()` escapes by itself and masks nothing: write it through \
                         specforge_common::remedy::printable",
                        self.name,
                        self.line_of(at)
                    ));
                }
            }
        }
        for (bang, _) in code.match_indices("!(") {
            let name = &code[..bang];
            let name = &name[name.rfind(|c: char| !ident_char(c)).map_or(0, |n| n + 1)..];
            if name.is_empty() {
                continue;
            }
            for (written, at) in self.debug_arguments(bang + 2) {
                if let Some(argument) = one_name(&written)
                    && self.is_text(at, argument)
                {
                    found.push(format!(
                        "{}:{}: `{name}!` writes the text `{argument}` with `{{:?}}`, whose escapes mask nothing: \
                         write it through specforge_common::remedy::printable",
                        self.name,
                        self.line_of(at)
                    ));
                }
            }
        }
        found
    }
}

/// Every place the production code of a crate's `files` (each by its name) escapes text by itself, one line each.
pub(super) fn own_escapes(files: &BTreeMap<String, String>) -> Vec<String> {
    files
        .iter()
        .flat_map(|(name, source)| Scan::of(name, source).found())
        .collect()
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn no_crate_escapes_text_past_common_s_masking_escape() {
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
            // common holds the escapes, each masking first.
            if !src.is_dir() || krate.ends_with("kernel/common") {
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

/// The planted file: each line marked `// found` must be found, and no other.
const PLANTED: &str = r#"
use specforge_common::credential_shape::holds_a_credential;
use specforge_common::remedy::printable;

fn escapes(text: &str, c: char, path: &Path, name: Option<&str>, names: &[String], owned: String, index: usize) {
    let a = text.escape_default().to_string(); // found
    let b = c.escape_debug().to_string(); // found
    let c2 = text.escape_unicode().collect::<String>(); // found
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
    let typed: PathBuf = path.to_path_buf();
    let j = format!("{typed:?}"); // found
    let built = format!("a{text}");
    let k = format!("{built:?}"); // found
    let literal = "sk-21f575e1710302d99b29fac9c2b7d266";
    let l = format!("{literal:?}"); // found
    let m = names.iter().map(|n: &String| format!("{n:?}")).collect::<Vec<_>>(); // found
    let n = panic!("{text:?} is no root"); // found
    let os: &OsStr = path.as_os_str();
    let o = format!("{os:?}"); // found
    let os_owned: OsString = os.to_os_string();
    let p = format!("{:?}", &os_owned); // found
    // Through common's escape, which masks first: none is found.
    let fine = format!("{} is no root", specforge_common::remedy::printable(text));
    let fine = format!("{text} at index {index:?}");
    let fine = format!("{:?} entries", names.len());
    let fine = format!("{{:?}} is a placeholder, {text}");
    let fine = escape_debug_text(text);
    let fine = self.escape_default_width(text);
    let fine = shown.escape_default;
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

fn two(setting: &SettingValue, root: &str) {
    let f = printable(&setting.to_string());
    let g = format!("{setting:?} under {root}");
}

#[cfg(test)]
mod tests {
    fn quiet(text: &str) {
        let in_a_test = format!("{text:?}");
        let also = text.escape_default().to_string();
    }
}
"#;

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_scan_finds_every_escape_a_crate_writes_by_itself_and_no_correct_code() {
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
    // Every escape the scan knows is planted, so a typo in one fails here.
    for method in METHODS {
        assert!(
            PLANTED
                .lines()
                .any(|line| line.contains(&format!(".{method}(")) && line.ends_with("// found")),
            "no planted line found for `{method}`"
        );
    }
    for kind in TEXT_TYPES {
        assert!(
            PLANTED
                .lines()
                .any(|line| words(line, kind).next().is_some()),
            "no planted parameter or let of type `{kind}`"
        );
    }
}
