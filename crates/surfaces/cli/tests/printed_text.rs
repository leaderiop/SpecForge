//! The CLI prints only through its output module (`src/terminal.rs` and `src/shown.rs`, ADR 0230): an allow-list over
//! every CLI source read as Rust lexes it ([`lexed`]: no comment and no literal's text is code), each item under a
//! `#[cfg(test)]` attribute left out, and each file reached only through a `#[cfg(test)] mod` left out whole.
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
//! - A JSON document goes through a JSON door only (`Terminal::json`, `json_line`, `write_json_text`): never through a
//!   document, and no source makes JSON text with serde_json's own writers (`to_string`, `to_vec`, `to_writer`, a
//!   `json!` value's `to_string`), which leave C1 and the bidirectional controls raw: `remedy::json_document` is the
//!   safe serializer; and no source writes a `serde_json::Value` by its `Display` (`v.to_string()`, `{v}`, a `{}` given
//!   `v`), serde's own text, whichever door then writes it.
//!
//! The other crates have no `Terminal`: what they print by themselves is held by `other_crates`.

mod clippy_escapes;
mod declared_values;
mod lexed;
mod other_crates;
mod outside_json;
mod value_display;

use lexed::Lexed;
use specforge_repo_root::repo_root;
use std::collections::BTreeMap;
use std::path::Path;
use value_display::value_display;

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
        1,
        "the values `--pick` reaches in the pack",
    ),
    (
        "crates/surfaces/cli/src/context.rs",
        "write_json_text",
        1,
        "the context pack: a JSON document in every format",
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
        2,
        "a dot or markdown export, and the values `--pick` reaches in one",
    ),
    (
        "crates/surfaces/cli/src/export.rs",
        "write_json_text",
        1,
        "a graph, context or brief export: the emitter's JSON",
    ),
    (
        "crates/surfaces/cli/src/extension_command.rs",
        "write_document",
        3,
        "a guest's stderr, its stdout under `human`, a human refusal",
    ),
    (
        "crates/surfaces/cli/src/extension_command.rs",
        "write_json_text",
        2,
        "a guest's stdout and a refusal under `--format json`: JSON text",
    ),
    (
        "crates/surfaces/cli/src/extension_command/plan.rs",
        "write_document",
        7,
        "a guest's stderr, its stdout under `human`, `--pick` values, the plan's diff",
    ),
    (
        "crates/surfaces/cli/src/format.rs",
        "write_document",
        3,
        "the unified diff of a file, a file a check names (data into a pipe, D-26), and a formatted file",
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
        "a status line a harness reads, and the hook's stderr",
    ),
    (
        "crates/surfaces/cli/src/hook.rs",
        "write_json_text",
        1,
        "the hook answer a harness reads as JSON",
    ),
    (
        "crates/surfaces/cli/src/infer_guide.rs",
        "write_document",
        1,
        "a kind's guide and example, indented, through `Terminal::out_text`",
    ),
    (
        "crates/surfaces/cli/src/infer_status.rs",
        "write_document",
        1,
        "render_human: each line held (`line!`)",
    ),
    (
        "crates/surfaces/cli/src/main.rs",
        "write_document",
        1,
        "a shell's completion script (data into a pipe: a shell completes an allowed value by its exact text)",
    ),
    (
        "crates/surfaces/cli/src/mcp.rs",
        "output",
        1,
        "the MCP stdio transport: each JSON-RPC line from the safe serializer (`remedy::json_document`)",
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
        "the model document as markdown, mermaid, dot or dbml",
    ),
    (
        "crates/surfaces/cli/src/model.rs",
        "write_json_text",
        1,
        "the model document as JSON",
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
        "the project's outline as markdown, mermaid or dot",
    ),
    (
        "crates/surfaces/cli/src/outline.rs",
        "write_json_text",
        1,
        "the project's outline as JSON",
    ),
    (
        "crates/surfaces/cli/src/pick.rs",
        "write_document",
        1,
        "the values `--pick` reaches: a string exact into a pipe (ADR 0339 D4), an object or array the safe serializer's JSON",
    ),
    (
        "crates/surfaces/cli/src/prompt.rs",
        "write_document",
        2,
        "a prompt's rendered messages (prose, through `shown::prose` first: D-31), and the guest's stderr",
    ),
    (
        "crates/surfaces/cli/src/query.rs",
        "write_document",
        1,
        "the values `--pick` reaches in the query document",
    ),
    (
        "crates/surfaces/cli/src/query.rs",
        "write_json_text",
        1,
        "the query document: JSON in every format",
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
        3,
        "a blob's text, and a file's patch with its header or a binary file's: data into a pipe (D-26)",
    ),
    (
        "crates/surfaces/cli/src/watch.rs",
        "write_json_text",
        1,
        "a watch event under `--format json`",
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
    // Clap's own printing of an error, which holds the words typed raw (`Terminal::clap_error` holds them).
    "error.print()",
    "error.exit()",
];

/// Each place `code` names the process's stdio ([`STDIO`]). A longer name (`eprintln!` holds `println!`) or a method of a
/// value (a captured run's `.stdout()`) is none.
fn stdio_uses(code: &str) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    for token in STDIO {
        for (at, _) in code.match_indices(token) {
            let before = code[..at].chars().next_back();
            if !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                found.push((at, *token));
            }
        }
    }
    found
}

/// serde_json's own writers of JSON text, which leave C1 and the bidirectional controls raw.
const SERDE_TEXT: &[&str] = &[
    "serde_json::to_string",
    "serde_json::to_vec",
    "serde_json::to_writer",
];

/// The arguments of the call whose `(` ends at `open`, to its balanced `)`.
fn call_args(code: &str, open: usize) -> &str {
    let mut depth = 1i64;
    for (i, c) in code[open..].char_indices() {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        if depth == 0 {
            return &code[open..open + i];
        }
    }
    &code[open..]
}

/// Every rule the production code of the CLI file `name` ([`Lexed::production`]) breaks, one line each.
fn violations(name: &str, source: &str) -> Vec<String> {
    let lexed = Lexed::of(source);
    let code = lexed.production();
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let mut found = Vec::new();
    let output = OUTPUT.contains(&name);
    if name != OUTPUT[0] {
        for (at, token) in stdio_uses(&code) {
            found.push(format!(
                "{name}:{}: `{token}` outside the terminal",
                line_of(at)
            ));
        }
    }
    if !output {
        for (at, _) in code.match_indices("printable") {
            found.push(format!(
                "{name}:{}: an escape outside the output module",
                line_of(at)
            ));
        }
        for token in SERDE_TEXT {
            for (at, _) in code.match_indices(token) {
                found.push(format!(
                    "{name}:{}: JSON text made by `{token}`: write it through a JSON door",
                    line_of(at)
                ));
            }
        }
        for (at, _) in code.match_indices("json!(") {
            let open = at + "json!(".len();
            let after = &code[(open + call_args(&code, open).len() + 1).min(code.len())..];
            if after.trim_start().starts_with(".to_string()") {
                found.push(format!(
                    "{name}:{}: JSON text made by a `json!` value's `to_string`: write it through a JSON door",
                    line_of(at)
                ));
            }
        }
        found.extend(value_display(name, source, &lexed, &code));
        for (at, _) in code.match_indices(".write_document(") {
            if call_args(&code, at + ".write_document(".len()).contains("json") {
                found.push(format!(
                    "{name}:{}: JSON through a document: write it through a JSON door",
                    line_of(at)
                ));
            }
        }
    }
    for door in [
        "write_document",
        "write_rendered",
        "write_json_text",
        "output",
    ] {
        let call = format!(".{door}(");
        let count = code.match_indices(&call).count();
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
            if !inside {
                found.push(format!(
                    "{name}:{}: `shown::text` outside a document: a line holds its text itself",
                    line_of(at)
                ));
            }
        }
        for (at, _) in code.match_indices("push_str(&format!(") {
            found.push(format!(
                "{name}:{}: a document's line built raw: hold it (`shown::held`)",
                line_of(at)
            ));
        }
    }
    for sink in LINES {
        for (at, _) in code.match_indices(sink) {
            let before = code[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            // The literal's own text: an escaped line break before its end, or a raw one (a raw string escapes none).
            let Some(literal) = lexed.literal_after(at + sink.len()) else {
                continue;
            };
            let text = &source[literal.start..literal.end];
            let raw_break = text
                .match_indices('\n')
                .any(|(n, _)| literal.raw || !text[..n].ends_with('\\'));
            if raw_break || (!literal.raw && text.trim_end_matches("\\n").contains("\\n")) {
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
    let src = root.join("crates/surfaces/cli/src");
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
    // A file reached only through a `#[cfg(test)] mod` asserts on text a captured terminal wrote; it prints none.
    let tests = lexed::test_only(&texts);
    assert!(
        tests.contains("extension_command/tests.rs"),
        "a test module is found by its `#[cfg(test)] mod`: {tests:?}"
    );
    let mut found = Vec::new();
    for (name, text) in &texts {
        if !tests.contains(name) {
            found.extend(violations(&format!("crates/surfaces/cli/src/{name}"), text));
        }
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

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_scan_lexes_rust_so_no_literal_or_comment_hides_a_print_and_no_json_takes_another_door() {
    // Raw strings whose `\"` escapes nothing, one with a bare `"` before a `{` that a string scan reads as code;
    // `#[cfg(test)]` in a comment and in a string, which
    // mark no item; a nested block comment; a character literal of a quote, and a lifetime; then JSON through a
    // document, serde_json's text, and a raw string's line break in a line.
    let planted = r##"
#[cfg(test)]
mod tests {
    const X: &str = r#"a\"{"#;
    const Y: &str = r#"a"{"#;
    fn quiet() { println!("in the test module"); }
}

fn after_a_raw_string(t: &Terminal) {
    let p = r"\";
    println!("after a raw string");
}

// #[cfg(test)]
const NOT_AN_ATTRIBUTE: &str = "#[cfg(test)]";
fn after_text_naming_cfg_test() {
    eprintln!("not a test item");
}

/* outer /* inner */ println!("in a comment"); */
fn after_a_nested_comment(t: &Terminal, v: &Value) {
    let quote = '"';
    let label: &'static str = "x";
    print!("after a character literal");
    t.write_document(Stream::Out, &serde_json::to_string(&v).unwrap());
    let refused = serde_json::json!({"code": "E1"}).to_string();
    outln!(t, r"a raw
line");
    outln!(t, "continued \
        on one line");
}
"##;
    let mut found = violations("planted.rs", planted);
    found.sort();
    let mut expected = [
        "planted.rs: 1 `.write_document(..)`, the allow-list names 0",
        "planted.rs:11: `println!(` outside the terminal",
        "planted.rs:17: `eprintln!(` outside the terminal",
        "planted.rs:24: `print!(` outside the terminal",
        "planted.rs:25: JSON text made by `serde_json::to_string`: write it through a JSON door",
        "planted.rs:25: JSON through a document: write it through a JSON door",
        "planted.rs:26: JSON text made by a `json!` value's `to_string`: write it through a JSON door",
        "planted.rs:27: outln!(..) lays out a line of its own: write each line with its own call",
    ];
    expected.sort();
    assert_eq!(found, expected);
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_file_is_left_out_only_when_a_test_module_alone_reaches_it() {
    let texts: BTreeMap<String, String> = [
        (
            "main.rs",
            "#[cfg(test)]\nmod t;\nmod p;\n#[cfg(test)]\nmod both;\n#[cfg(not(test))]\nmod both;\n\
             // mod commented;\nconst S: &str = \"mod quoted;\";\n",
        ),
        ("t.rs", "mod deeper;\n"),
        ("t/deeper.rs", ""),
        ("p.rs", "#[cfg(test)]\nmod tests;\nmod q;\n"),
        ("p/tests.rs", ""),
        ("p/q.rs", ""),
        ("both.rs", ""),
        ("commented.rs", ""),
        ("quoted.rs", ""),
        ("orphan_tests.rs", ""),
    ]
    .into_iter()
    .map(|(name, text)| (name.to_string(), text.to_string()))
    .collect();
    let tests: Vec<String> = lexed::test_only(&texts).into_iter().collect();
    assert_eq!(tests, ["p/tests.rs", "t.rs", "t/deeper.rs"]);
}
