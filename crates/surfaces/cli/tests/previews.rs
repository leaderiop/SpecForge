//! What `--format json` prints for a preview and for a run that changed nothing (ADR 0162): a preview lists no
//! `files_written`; a run lists every file it wrote, `[]` when none.

use crate::support::{Cli, TestProject};
use serde_json::{Value, json};
use specforge_test_macros::test as specforge_test;

fn json_of(project: &TestProject, args: &[&str]) -> Value {
    let run = Cli::on(project).run(args);
    assert_eq!(run.code, 0, "{args:?}\n{}", run.stdout);
    serde_json::from_str(&run.stdout).unwrap()
}

#[specforge_test(requirement = "FEATURE-006")]
fn a_run_that_changes_nothing_lists_no_file() {
    let project = crate::edit::planned();
    let link = ["link", "01", "requirements", "TASK-04", "--format", "json"];
    let first = json_of(&project, &link);
    assert_eq!(
        first["files_written"],
        json!(["spec/roadmap.spec"]),
        "{first}"
    );
    let again = json_of(&project, &link);
    assert_eq!(again["entities"], json!([]), "{again}");
    assert_eq!(again["files_written"], json!([]), "{again}");
}

#[specforge_test(requirement = "INVARIANT-021")]
fn an_add_dry_run_of_a_present_extension_lists_no_file() {
    let project = TestProject::new().without_config();
    project.write(
        "specforge.json",
        r#"{"name": "demo", "version": "0.1.0", "extensions": ["@code/core"]}"#,
    );
    let dry = json_of(
        &project,
        &["add", "@code/core", "--dry-run", "--format", "json"],
    );
    let run = json_of(&project, &["add", "@code/core", "--format", "json"]);
    assert!(dry.get("files_written").is_none(), "{dry}");
    assert_eq!(run["files_written"], json!([]), "{run}");
    assert_ne!(dry, run);
}
