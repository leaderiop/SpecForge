//! Every line the CLI prints of a diagnostic's message or help, a refusal or a doctor finding goes through the one
//! helper, `src/shown.rs` (`shown::text`, `shown::line`), or a renderer that escapes it (`render_plain`,
//! `render_diagnostics`, `outcome::error_lines`): a source scan, so a new printing site cannot forget it. No other CLI
//! source calls an escape of its own (`remedy::printable*`): one copy, one place to fix.

use specforge_repo_root::repo_root;
use std::path::Path;

/// The macros and calls that print or build a printed line.
const SINKS: &[&str] = &[
    "outln!(",
    "errln!(",
    "out!(",
    "err!(",
    "format!(",
    "format_args!(",
    "line!(",
    "write!(",
    "writeln!(",
    "println!(",
    "eprintln!(",
    "push_str(",
];

/// The fields that hold a diagnostic's, a refusal's or a doctor finding's text (`check` is a finding's message).
const FIELDS: &[&str] = &["message", "suggestion", "remediation", "check"];

/// The calls a field may be printed through: the helper, and the renderers that escape their diagnostic.
const WRAPS: &[&str] = &[
    "shown::text",
    "shown::line",
    "render_plain",
    "render_diagnostics",
    "error_lines",
];

/// The helper: the one CLI source that escapes.
const HELPER: &str = "crates/surfaces/cli/src/shown.rs";

/// Where `source` (the CLI file `name`) prints a field raw or escapes on its own, one line each.
fn violations(name: &str, source: &str) -> Vec<String> {
    let code = source
        .split("\n#[cfg(test)]")
        .next()
        .unwrap_or(source)
        .to_string();
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let mut found = Vec::new();
    // An escape of its own (a comment may name one).
    for (at, _) in code.match_indices("printable") {
        let rest = &code[at + "printable".len()..];
        let line_start = code[..at].rfind('\n').map_or(0, |n| n + 1);
        let commented = code[line_start..at].contains("//");
        if !rest.starts_with("_json") && !commented {
            found.push(format!(
                "{name}:{}: an escape outside {HELPER}",
                line_of(at)
            ));
        }
    }
    // A name bound to a field (`Some(hint) = &d.suggestion`, `let message = &e.message`), then printed bare.
    let mut bound: Vec<String> = Vec::new();
    for line in code.lines() {
        for field in FIELDS {
            let Some(at) = field_at(line, field) else {
                continue;
            };
            let before = &line[..at];
            // Only a binding of the field itself (`= &d.suggestion`), not of a line built from it.
            let path = before
                .rsplit_once('=')
                .map(|(_, p)| p.trim().trim_start_matches('&'));
            if !path.is_some_and(|p| {
                p.chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
            }) {
                continue;
            }
            let name = before
                .rsplit_once("Some(")
                .and_then(|(_, n)| n.split_once(')'))
                .map(|(n, _)| n)
                .or_else(|| {
                    before
                        .rsplit_once("let ")
                        .and_then(|(_, n)| n.split_once('='))
                        .map(|(n, _)| n)
                })
                .map(|n| n.trim().trim_start_matches("mut ").to_string());
            if let Some(name) = name
                && !name.is_empty()
                && name.chars().all(|c| c.is_alphanumeric() || c == '_')
            {
                bound.push(name);
            }
        }
    }
    for sink in SINKS {
        for (start, _) in code.match_indices(sink) {
            let args_at = start + sink.len();
            let Some(args) = arguments(&code[args_at..]) else {
                continue;
            };
            for field in FIELDS {
                let mut from = 0;
                while let Some(at) = field_at(&args[from..], field) {
                    let at = from + at;
                    if !wrapped(&args[..at]) {
                        found.push(format!(
                            "{name}:{}: {sink}..) prints .{field} outside the helper",
                            line_of(args_at + at)
                        ));
                    }
                    from = at + 1;
                }
            }
            for name_bound in &bound {
                let inline = [format!("{{{name_bound}}}"), format!("{{{name_bound}:")];
                let bare = args
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .any(|token| token == name_bound || token == format!("&{name_bound}"));
                if inline.iter().any(|i| args.contains(i.as_str())) || bare {
                    found.push(format!(
                        "{name}:{}: {sink}..) prints `{name_bound}` (a message or help) outside the helper",
                        line_of(start)
                    ));
                }
            }
        }
    }
    found
}

/// Where `.field` is read in `text` (a field, not a method call, and not a longer name).
fn field_at(text: &str, field: &str) -> Option<usize> {
    let dotted = format!(".{field}");
    let mut from = 0;
    while let Some(at) = text[from..].find(&dotted) {
        let at = from + at;
        let after = text[at + dotted.len()..].chars().next();
        if !after.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '(') {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

/// The text of the arguments that start `text` (just after the sink's `(`), up to its closing `)`; string literals are
/// skipped, so a parenthesis in one does not count.
fn arguments(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let (mut depth, mut i) = (1usize, 0usize);
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[..i]);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Whether the end of `before` (a sink's arguments up to a field) is inside a call to one of [`WRAPS`].
fn wrapped(before: &str) -> bool {
    let mut open: Vec<usize> = Vec::new();
    let bytes = before.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'(' => open.push(i),
            b')' => {
                open.pop();
            }
            _ => {}
        }
        i += 1;
    }
    open.iter()
        .any(|&at| WRAPS.iter().any(|w| before[..at].trim_end().ends_with(w)))
}

fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_cli_prints_a_message_or_a_help_only_through_the_helper() {
    let root = repo_root();
    let mut files = Vec::new();
    sources(&root.join("crates/surfaces/cli/src"), &mut files);
    files.sort();
    let mut found = Vec::new();
    for file in files {
        let name = file
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        // The helper escapes; a test module asserts on text, it prints none.
        let is_test = name.ends_with("tests.rs") || name.contains("_tests/");
        if name == HELPER || is_test {
            continue;
        }
        found.extend(violations(&name, &std::fs::read_to_string(&file).unwrap()));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_scan_finds_a_raw_message_a_bound_help_and_an_escape_of_its_own() {
    let planted = r#"
fn a(t: &Terminal, d: &Diagnostic) {
    errln!(t, "{}[{}]: {}", d.severity, d.code, d.message);
    if let Some(hint) = &d.suggestion {
        errln!(t, "  hint: {hint}");
    }
    outln!(t, "{}", specforge_common::remedy::printable_lines(&d.message));
    outln!(t, "{}", shown::text(&d.message));
    let x = format!("error[{}]: {}", d.code, crate::shown::line(&d.message));
}
"#;
    let mut found = violations("planted.rs", planted);
    found.sort();
    assert_eq!(
        found,
        [
            "planted.rs:3: errln!(..) prints .message outside the helper",
            "planted.rs:5: errln!(..) prints `hint` (a message or help) outside the helper",
            "planted.rs:7: an escape outside crates/surfaces/cli/src/shown.rs",
            "planted.rs:7: outln!(..) prints .message outside the helper",
        ]
    );
}
