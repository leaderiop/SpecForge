//! The text re-ports of the references: where the TDD reference keeps the RED record (v1.21-v1.22 row 86, upstream
//! #6311).

use super::files;

const TDD: &str = "gsd-core/references/tdd.md";

/// The embedded text of the reference `path`, as `specforge gsd reference <path>` serves it.
fn reference(path: &str) -> &'static str {
    gsd_core::prompts::asset(path).unwrap_or_else(|| panic!("{path} is not embedded"))
}

/// Upstream's red-evidence classifier, which `@gsd/core` does not have: its command, its verdict and its
/// per-worktree evidence directory.
const NO_CLASSIFIER: [&str; 4] = [
    "tdd-red-evidence",
    "RED_EVIDENCE_OK",
    ".gsd/tdd-evidence",
    "red-evidence pass",
];

/// v1.22 #86 (upstream #6311): the RED record and every report copied beside it go to a place git ignores, the
/// extension's state directory (`specforge init` lists `.specforge/` in `.gitignore`), so evidence is never committed by
/// accident. No `@gsd/core` pass reads the record, so no asset says `specforge check` classifies it, and every
/// `gsd/` code the TDD reference names is one `@gsd/core` declares.
#[test]
fn tdd_records_red_evidence_in_an_ignored_place() {
    let tdd = reference(TDD);
    assert!(
        tdd.contains("`.specforge/state/gsd__core/tdd-evidence/{phase}-{plan}/`"),
        "{TDD} names no git-ignored place for the RED record"
    );
    let codes: Vec<String> = gsd_core::codes::CODES
        .iter()
        .map(|c| format!("gsd/{}", c.id))
        .collect();
    for (at, _) in tdd.match_indices("gsd/") {
        let named: String = tdd[at..].chars().take(8).collect();
        if named[4..].starts_with(['E', 'W', 'I']) {
            assert!(
                codes.contains(&named),
                "{TDD} names {named}, which @gsd/core does not declare"
            );
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut hits = Vec::new();
    for dir in ["assets", "../security/assets"] {
        let base = root.join(dir);
        for path in files::under(&base) {
            if path.extension().is_some_and(|e| e == "md") {
                let rel = path.strip_prefix(&base).expect("under the base");
                let text = std::fs::read_to_string(&path).expect("an asset");
                for (n, line) in text.lines().enumerate() {
                    let checked = line.contains("specforge check")
                        && (line.contains("INVALID_RED")
                            || line.to_lowercase().contains("red evidence")
                            || line.contains("red-evidence"));
                    if checked || NO_CLASSIFIER.iter().any(|p| line.contains(p)) {
                        hits.push(format!("{}:{}: {}", rel.display(), n + 1, line.trim()));
                    }
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "names a red-evidence check @gsd/core does not run:\n{}",
        hits.join("\n")
    );
}
