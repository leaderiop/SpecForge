//! The shipped examples and a project of every builtin check as their goldens record.
//!
//! Each golden under `golden/examples/` is `specforge check --format json` of a temp copy of the example. When an
//! example changes, its golden is recorded on this branch with `SPECFORGE_BLESS=1`, and each diff is classified in
//! the round ledger. The `all_builtins` golden keeps its capture from the binary built at `655208c10`, the commit
//! before protocol 1.11.0 (ADR 0293 to 0296).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::support::{Cli, TestProject};

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/golden/examples/{name}.check.json"))
}

fn golden(name: &str) -> Value {
    let path = golden_path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// What `specforge check --format json` answers on `project`: its exit code and its diagnostics.
fn checked(project: &TestProject) -> Value {
    let run = Cli::on(project).document(&["check"]);
    json!({"exit_code": run.code, "diagnostics": run.json})
}

#[test]
fn every_example_checks_byte_identically() {
    for name in [
        "marketing",
        "product-launch",
        "regulated-process",
        "roadmap",
        "shop",
        "spec-driven-method",
        "todo-app",
    ] {
        let project =
            TestProject::copy_of(specforge_repo_root::repo_root().join("examples").join(name));
        let actual = checked(&project);
        if specforge_repo_root::bless() {
            let path = golden_path(name);
            let recorded = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok());
            if recorded.as_ref() != Some(&actual) {
                let text = serde_json::to_string_pretty(&actual).expect("a JSON value serializes");
                std::fs::write(&path, text + "\n")
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            }
            continue;
        }
        assert_eq!(actual, golden(name), "specforge check on examples/{name}");
    }
}

#[test]
fn a_project_of_every_builtin_checks_identically() {
    // The old set: its golden is the old set's (the spec text writes a `behavior`), and one project
    // loads one set of builtins (ADR 0369 D3).
    let names: Vec<&str> = specforge_component::builtins::Family::Old
        .builtins()
        .map(|builtin| builtin.name)
        .collect();
    let project = TestProject::new()
        .enabling(&names)
        .file(
            "main.spec",
            "behavior login \"Login\" {\n  contract \"The system MUST sign a user in\"\n  verify unit \"a known user signs in\"\n}\n",
        );

    assert_eq!(checked(&project), golden("all_builtins"));
}
