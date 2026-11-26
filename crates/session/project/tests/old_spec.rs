//! `fixtures/old-spec` is the frozen pre-swap text corpus (ADR 0394 D3): the parser, formatter, grammar, LSP and
//! scopes suites read it as text, and nothing loads it as a project.

use std::path::{Path, PathBuf};

/// The root literal, quote-terminated, split so this file never holds it.
const ROOT_LITERAL: &str = concat!("\"fixtures/", "old-spec\"");

/// The one source that names the root: the parser's corpus list, a text reader.
const CORPUS_LIST: &str = "crates/kernel/parser/src/testing.rs";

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
        .filter(|path| !path.ends_with(CORPUS_LIST))
        .filter(|path| std::fs::read_to_string(path).is_ok_and(|text| text.contains(ROOT_LITERAL)))
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string()
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "{ROOT_LITERAL} names old-spec's root, which only the parser's corpus list reads as text (ADR 0394 D3): \
         {offenders:?}"
    );
}
