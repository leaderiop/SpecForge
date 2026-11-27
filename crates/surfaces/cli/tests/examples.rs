//! The shipped examples and a project of every builtin check as their goldens record.
//!
//! Each golden under `golden/examples/` is `specforge check --format json` of a temp copy of the example, or of the
//! project of every builtin. When one changes, its golden is recorded on this branch with `SPECFORGE_BLESS=1`, and
//! each diff is classified in the commit that records it.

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
fn every_example_checks_as_its_golden_records() {
    for name in ["marketing", "roadmap", "shop", "todo-app"] {
        let project =
            TestProject::copy_of(specforge_repo_root::repo_root().join("examples").join(name));
        assert_checks_as_recorded(&project, name);
    }
}

#[test]
fn the_vscode_sample_checks_clean() {
    // A temp copy, so the check writes no `.specforge/` into the repository.
    let project = TestProject::copy_of(
        specforge_repo_root::repo_root().join("integrations/vscode/test/fixtures/sample-project"),
    );
    let cli = Cli::on(&project);

    let found = cli.run(&["query", "AUTH-01", "--depth", "0", "--pick", ".nodes[].id"]);
    assert_eq!(found.stdout.trim(), "AUTH-01", "{}", found.stderr);

    let check = cli.document(&["check"]);
    assert_eq!(check.code, 0, "{}{}", check.json, check.stderr);
    let reported: Vec<&Value> = check
        .json
        .as_array()
        .expect("check's diagnostics")
        .iter()
        .filter(|d| matches!(d["severity"].as_str(), Some("Error" | "Warning")))
        .collect();
    assert!(reported.is_empty(), "{reported:?}");
}

/// `project` checks as the golden `name` records; under `SPECFORGE_BLESS=1` the golden is re-recorded instead.
fn assert_checks_as_recorded(project: &TestProject, name: &str) {
    let actual = checked(project);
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
        return;
    }
    assert_eq!(actual, golden(name), "specforge check of {name}");
}

#[test]
fn a_project_of_every_builtin_checks_identically() {
    // The set that loads into one project (ADR 0369 D3), its spec two `@gsd/core` requirements: one clean, one out
    // of scope with no reason, which `@gsd/core`'s declared rule E105 reports, so the golden shows the checks ran.
    let names: Vec<&str> = specforge_component::builtins::Family::Gsd
        .builtins()
        .map(|builtin| builtin.name)
        .collect();
    let project = TestProject::new().enabling(&names).file(
        "main.spec",
        "requirement LOGIN-01 \"A known user signs in\" {\n  text     \"The system signs a known user in\"\n  category \"Login\"\n  tier     v1\n}\n\n\
         requirement LOGIN-02 \"A known user signs out\" {\n  text     \"The system signs a user out\"\n  category \"Login\"\n  tier     out_of_scope\n}\n",
    );

    assert_checks_as_recorded(&project, "all_builtins");
    let recorded = golden("all_builtins");
    let ran = recorded["diagnostics"].as_array().unwrap().iter().any(|d| {
        d["code"] == "gsd/E105"
            && d["origin"] == "@gsd/core"
            && d["message"]
                .as_str()
                .is_some_and(|message| message.contains("'LOGIN-02'"))
    });
    assert!(
        ran,
        "@gsd/core's E105 did not report LOGIN-02: the set's checks did not run: {recorded}"
    );
}
