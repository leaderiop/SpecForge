//! `fixtures/old-spec` is the frozen pre-swap text corpus (ADR 0394 D3): the parser, formatter, grammar, LSP and
//! scopes suites read it as text, and nothing loads it as a project.

use std::path::{Path, PathBuf};

/// The root's directory name: any spelling of a path into it (`"fixtures/old-spec/spec"`,
/// `join("fixtures").join("old-spec")`, a `format!`) holds it.
const ROOT_NAME: &str = "old-spec";

/// The sources that name the root, each a text reader or a path table: a new one is added here on purpose.
const TEXT_READERS: &[&str] = &[
    // The parser's corpus list, and the corpus suites over it.
    "crates/kernel/parser/src/testing.rs",
    "crates/kernel/parser/src/expr/tests.rs",
    "crates/kernel/parser/tests/lex.rs",
    "crates/kernel/tree-sitter/tests/recovery.rs",
    "crates/app/ops/src/authoring/format/edits.rs",
    // The LSP token agreement (structural view, no extension, ADR 0394 D3).
    "crates/surfaces/lsp/tests/main.rs",
    // The scopes test parses the corpus over a fake registry.
    "crates/session/project/tests/scopes.rs",
    // This guard.
    "crates/session/project/tests/old_spec.rs",
    // The gate's read-from-outside table and its test.
    "gate/src/checks.rs",
    "gate/src/checks/tests.rs",
    // The X3 count's exclusion table and its test (ADR 0394 D11): a path pattern, never a read.
    "gate/src/x3.rs",
    "gate/src/x3/tests.rs",
];

/// Every `.rs` file under `dir`, skipping `target` and hidden directories.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn old_spec_is_text_only() {
    let root = specforge_repo_root::repo_root();
    let manifest = root.join("fixtures/old-spec/specforge.json");
    assert!(
        !manifest.exists(),
        "{} is back: old-spec is text only (ADR 0394 D3), and with a manifest a test could compile it as a \
         project; without one compile_at climbs to the repository root's specforge.json (Pitfall 3)",
        manifest.display()
    );
    let mut files = Vec::new();
    for dir in ["crates", "gate", "xtask", "gsd"] {
        rust_files(&root.join(dir), &mut files);
    }
    assert!(files.len() > 1_000, "found only {} .rs files", files.len());
    let offenders: Vec<String> = files
        .iter()
        .filter(|path| !TEXT_READERS.iter().any(|reader| path.ends_with(reader)))
        .filter(|path| std::fs::read_to_string(path).is_ok_and(|text| text.contains(ROOT_NAME)))
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string()
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "these name {ROOT_NAME}, which only the listed text readers read (ADR 0394 D3); a test that compiles it \
         climbs to the repository's specforge.json: {offenders:?}"
    );
}
