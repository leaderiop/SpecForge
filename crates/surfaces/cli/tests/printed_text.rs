//! The CLI prints only through its output module (`src/terminal.rs` and `src/shown.rs`, ADR 0230): an allow-list over
//! every CLI source, whole files, items under `#[cfg(test)]` (a test module by its braces) left out.
//!
//! - No source but `terminal.rs` writes the process's stdio (`print!`, `eprintln!`, `dbg!`, `stdout()`, a `writeln!` to
//!   `stderr()`): everything else writes through a `Terminal`.
//! - A line (`outln!`, `errln!`, `out!`, `err!`) is the safe door: the terminal escapes it and indents every line
//!   after its first, so nothing a line interpolates (a message, a name, a path, an error) acts on a terminal or starts
//!   a line of its own. Its literal lays out no line of its own either: a line break only at its end.
//! - The other two doors, a document (`.write_document(`, text that lays out its own lines) and rendered colour
//!   (`.write_rendered(`), are allowed only where [`DOORS`] names them, each with its reason; a line a builder pushes
//!   onto such a text is held as a line is (`shown::held`), never a raw `push_str(&format!(..))`.
//! - No source but the output module escapes (`remedy::printable*`): one copy, one place to fix.

use specforge_repo_root::repo_root;
use std::path::Path;

/// The output module: the terminal (the one writer of stdio) and the escapes it and every door use.
const OUTPUT: &[&str] = &[
    "crates/surfaces/cli/src/terminal.rs",
    "crates/surfaces/cli/src/shown.rs",
];

/// Each place a command writes a document or rendered colour: the file, the door, how many times, and why the text
/// lays out its own lines (or carries a renderer's colour) and quotes project text only escaped on one line.
const DOORS: &[(&str, &str, usize, &str)] = &[
    (
        "crates/surfaces/cli/src/analyze.rs",
        "write_rendered",
        2,
        "render_diagnostics and diagnostic_summary, coloured: a message indented by the renderer",
    ),
    (
        "crates/surfaces/cli/src/check.rs",
        "write_rendered",
        2,
        "render_diagnostics and the coloured summary with its filter note",
    ),
    (
        "crates/surfaces/cli/src/collect.rs",
        "write_document",
        1,
        "the plan's unified diff of files",
    ),
    (
        "crates/surfaces/cli/src/context.rs",
        "write_document",
        2,
        "the context pack, and the values `--pick` reaches in it",
    ),
    (
        "crates/surfaces/cli/src/doctor.rs",
        "write_document",
        1,
        "render_human: each line held (`line!`), a name and a source on one line",
    ),
    (
        "crates/surfaces/cli/src/edit.rs",
        "write_document",
        1,
        "the edit's unified diff of files",
    ),
    (
        "crates/surfaces/cli/src/explain.rs",
        "write_document",
        1,
        "the catalogue's explanation, wrapped",
    ),
    (
        "crates/surfaces/cli/src/explain.rs",
        "write_rendered",
        1,
        "the catalogue code in bold where stdout is coloured",
    ),
    (
        "crates/surfaces/cli/src/export.rs",
        "write_document",
        3,
        "an export document, and the values `--pick` reaches in it",
    ),
    (
        "crates/surfaces/cli/src/extension_command.rs",
        "write_document",
        4,
        "a guest's stdout and stderr passed through, clap's error, a human refusal",
    ),
    (
        "crates/surfaces/cli/src/extension_command.rs",
        "write_rendered",
        1,
        "clap's error, styled where the stream is coloured",
    ),
    (
        "crates/surfaces/cli/src/extension_command.rs",
        "write_json_text",
        1,
        "a refusal under `--format json`: a builder's serde_json text",
    ),
    (
        "crates/surfaces/cli/src/extension_command/plan.rs",
        "write_document",
        8,
        "a guest's stdout and stderr passed through, `--pick` values, the plan's diff",
    ),
    (
        "crates/surfaces/cli/src/format.rs",
        "write_document",
        2,
        "the unified diff of a file, and a formatted file",
    ),
    (
        "crates/surfaces/cli/src/harness.rs",
        "write_document",
        1,
        "the unified diff of a harness file",
    ),
    (
        "crates/surfaces/cli/src/hook.rs",
        "write_document",
        3,
        "the hook answer a harness reads, and the hook's stderr",
    ),
    (
        "crates/surfaces/cli/src/infer_guide.rs",
        "write_document",
        3,
        "a kind's guide and example, indented",
    ),
    (
        "crates/surfaces/cli/src/infer_status.rs",
        "write_document",
        1,
        "render_human: each line held (`line!`)",
    ),
    (
        "crates/surfaces/cli/src/main.rs",
        "writer",
        1,
        "clap_complete writes a shell's completion script",
    ),
    (
        "crates/surfaces/cli/src/mcp.rs",
        "output",
        1,
        "the MCP transport: JSON-RPC serde escapes",
    ),
    (
        "crates/surfaces/cli/src/migrate.rs",
        "write_document",
        1,
        "the migration's unified diff, escaped",
    ),
    (
        "crates/surfaces/cli/src/model.rs",
        "write_document",
        1,
        "the model document",
    ),
    (
        "crates/surfaces/cli/src/new.rs",
        "write_document",
        4,
        "clap's error and long help",
    ),
    (
        "crates/surfaces/cli/src/notes.rs",
        "write_document",
        1,
        "a notice rendered plain: its message's later lines indented by the renderer",
    ),
    (
        "crates/surfaces/cli/src/outcome.rs",
        "write_document",
        1,
        "error_lines: each line held",
    ),
    (
        "crates/surfaces/cli/src/outline.rs",
        "write_document",
        1,
        "the project's outline",
    ),
    (
        "crates/surfaces/cli/src/pick.rs",
        "write_document",
        1,
        "the values `--pick` reaches: exact into a pipe (ADR 0339 D4)",
    ),
    (
        "crates/surfaces/cli/src/prompt.rs",
        "write_document",
        2,
        "a prompt's rendered messages, and the guest's stderr",
    ),
    (
        "crates/surfaces/cli/src/query.rs",
        "write_document",
        2,
        "the query document, and the values `--pick` reaches in it",
    ),
    (
        "crates/surfaces/cli/src/trace.rs",
        "write_document",
        2,
        "plan_text and trace_text: each line held",
    ),
    (
        "crates/surfaces/cli/src/verbs/files.rs",
        "write_document",
        1,
        "a file's text: exact into a pipe",
    ),
    (
        "crates/surfaces/cli/src/verbs/git.rs",
        "write_document",
        2,
        "a blob's text and a file's patch, escaped",
    ),
];

/// The line sinks: their literal lays out no line of its own.
const LINES: &[&str] = &["outln!(", "errln!(", "out!(", "err!("];

/// What names the process's stdio outside the terminal.
const STDIO: &[&str] = &[
    "print!(",
    "println!(",
    "eprint!(",
    "eprintln!(",
    "dbg!(",
    "stdout()",
    "stderr()",
];

/// `source` with every item under `#[cfg(test)]` blanked (each byte a space, line breaks kept, so a line number
/// still holds): a `mod … { … }` to its closing brace, a `mod …;`, or the next item to its `;` or its block's end.
fn production(source: &str) -> String {
    let mut out: Vec<u8> = source.as_bytes().to_vec();
    let mut from = 0;
    while let Some(at) = source[from..].find("#[cfg(test)]") {
        let start = from + at;
        let item = start + "#[cfg(test)]".len();
        let end = item_end(source, item);
        for byte in &mut out[start..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
        from = end;
    }
    String::from_utf8(out).expect("blanking keeps UTF-8: only ASCII is written")
}

/// Where the item that starts at or after `at` ends: after its `;` when that comes before any `{`, else after the brace
/// that closes its first `{`. Strings, characters and comments are skipped.
fn item_end(source: &str, at: usize) -> usize {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut i = at;
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' => i = string_end(bytes, i),
            b'\'' if bytes.get(i + 2) == Some(&b'\'') || bytes.get(i + 1) == Some(&b'\\') => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'\'' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            b';' if depth == 0 => return i + 1,
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

/// The index of the closing quote of the string literal whose opening quote is at `at`.
fn string_end(bytes: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    while i < bytes.len() && bytes[i] != b'"' {
        i += if bytes[i] == b'\\' { 2 } else { 1 };
    }
    i
}

/// Every rule [`production`]`(source)` of the CLI file `name` breaks, one line each.
fn violations(name: &str, source: &str) -> Vec<String> {
    let code = production(source);
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let commented = |at: usize| {
        let start = code[..at].rfind('\n').map_or(0, |n| n + 1);
        code[start..at].contains("//")
    };
    let mut found = Vec::new();
    let output = OUTPUT.contains(&name);
    if name != OUTPUT[0] {
        for token in STDIO {
            for (at, _) in code.match_indices(token) {
                // A longer name (`eprintln!` holds `println!`) or a method of a value (a captured run's
                // `.stdout()`) is no stdio of the process.
                let before = code[..at].chars().next_back();
                let longer = before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.');
                if !longer && !commented(at) {
                    found.push(format!(
                        "{name}:{}: `{token}` outside the terminal",
                        line_of(at)
                    ));
                }
            }
        }
    }
    if !output {
        for (at, _) in code.match_indices("printable") {
            if !commented(at) {
                found.push(format!(
                    "{name}:{}: an escape outside the output module",
                    line_of(at)
                ));
            }
        }
    }
    for door in [
        "write_document",
        "write_rendered",
        "write_json_text",
        "writer",
        "output",
    ] {
        let call = format!(".{door}(");
        let count = code
            .match_indices(&call)
            .filter(|(at, _)| !commented(*at))
            .count();
        let allowed = DOORS
            .iter()
            .filter(|(file, d, _, _)| *file == name && *d == door)
            .map(|(_, _, n, _)| *n)
            .sum::<usize>();
        if count != allowed && !output {
            found.push(format!(
                "{name}: {count} `{call}..)`, the allow-list names {allowed}"
            ));
        }
    }
    if !output {
        // A line escapes what it interpolates, its later lines indented: `shown::text`, which keeps a line break, is
        // only a document's text.
        for (at, _) in code.match_indices("shown::text(") {
            let inside = code[..at].rfind(".write_document(").is_some_and(|call| {
                let open = call + ".write_document(".len();
                // Still inside the call: its parenthesis is not closed anywhere before `at`.
                let mut depth = 0i64;
                code[open..at].chars().all(|c| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth >= 0
                })
            });
            if !inside && !commented(at) {
                found.push(format!(
                    "{name}:{}: `shown::text` outside a document: a line holds its text itself",
                    line_of(at)
                ));
            }
        }
        for (at, _) in code.match_indices("push_str(&format!(") {
            if !commented(at) {
                found.push(format!(
                    "{name}:{}: a document's line built raw: hold it (`shown::held`)",
                    line_of(at)
                ));
            }
        }
    }
    for sink in LINES {
        for (at, _) in code.match_indices(sink) {
            let before = code[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let args = &code[at + sink.len()..];
            let Some(open) = args.find('"') else {
                continue;
            };
            let close = string_end(args.as_bytes(), open);
            let literal = &args[open + 1..close];
            if literal.trim_end_matches("\\n").contains("\\n") {
                found.push(format!(
                    "{name}:{}: {sink}..) lays out a line of its own: write each line with its own call",
                    line_of(at)
                ));
            }
        }
    }
    found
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
fn the_cli_prints_only_through_its_output_module() {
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
        // A test file (`tests.rs`, a `*_tests/` module) asserts on text a captured terminal wrote; it prints none.
        if name.ends_with("tests.rs") || name.contains("_tests/") {
            continue;
        }
        found.extend(violations(&name, &std::fs::read_to_string(&file).unwrap()));
    }
    for (file, _, _, _) in DOORS {
        assert!(
            root.join(file).is_file(),
            "the allow-list names {file}, which is gone"
        );
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_scan_reads_the_whole_file_but_a_test_module_and_finds_every_way_around_the_terminal() {
    let planted = r#"
use std::io::Write;

#[cfg(test)]
mod tests {
    fn quiet() {
        println!("a test prints what it likes {}", "}");
    }
}

fn a(t: &Terminal, path: &Path) {
    println!("after the test module");
    writeln!(std::io::stderr(), "to stderr").ok();
    t.write_document(Stream::Out, &format!("{}", path.display()));
    outln!(t, "first\nerror[E001]: second");
    outln!(t, "a line and a blank one\n");
    outln!(t, "{}", specforge_common::remedy::printable("x"));
    let mut report = String::new();
    report.push_str(&format!("  {}\n", path.display()));
    let message = format!("error[E1]: {}\n", crate::shown::text(&report));
    t.write_document(Stream::Err, &crate::shown::text(&message));
}

#[cfg(test)]
fn helper() {
    eprintln!("a test helper");
}
"#;
    let mut found = violations("planted.rs", planted);
    found.sort();
    assert_eq!(
        found,
        [
            "planted.rs: 2 `.write_document(..)`, the allow-list names 0",
            "planted.rs:12: `println!(` outside the terminal",
            "planted.rs:13: `stderr()` outside the terminal",
            "planted.rs:15: outln!(..) lays out a line of its own: write each line with its own call",
            "planted.rs:17: an escape outside the output module",
            "planted.rs:19: a document's line built raw: hold it (`shown::held`)",
            "planted.rs:20: `shown::text` outside a document: a line holds its text itself",
        ]
    );
}
