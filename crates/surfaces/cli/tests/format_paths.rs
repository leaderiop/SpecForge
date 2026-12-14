//! What `format` names and refuses on its command line (ADR 0242): a path that names nothing, the name of a
//! file the run found, and `--stdin` beside paths.

use crate::support::{Cli, TestProject};
use specforge_test_macros::test as specforge_test;
use std::fs;

const MESSY: &str = "behavior bar \"Bar\" {\ncontract \"The system MUST work\"\n}\n";

fn project() -> TestProject {
    let project = TestProject::new().raw_config(r#"{"name":"test","version":"0.1.0"}"#);
    fs::create_dir_all(project.root().join("spec")).unwrap();
    fs::write(project.root().join("spec/bad.spec"), MESSY).unwrap();
    project
}

#[specforge_test(requirement = "FEATURE-009")]
fn format_refuses_a_path_that_names_nothing() {
    let project = project();
    let cli = Cli::on(&project);
    let run = cli.run(&["format", "--check", "more.spec"]).exits(1);
    assert!(
        run.stderr
            .contains("error[file_not_found]: 'more.spec' names no file or directory"),
        "{}",
        run.stderr
    );
    assert!(!run.stderr.contains("hint:"), "{}", run.stderr);
    cli.run(&["format", "--check", "nodir/"]).exits(1);
    let json = cli.document(&["format", "--check", "more.spec"]);
    assert_eq!(json.code, 1);
    assert_eq!(json.json["code"], "file_not_found", "{}", json.json);
}

#[specforge_test(requirement = "FEATURE-009")]
fn format_names_a_file_it_found_from_the_project_root() {
    let project = project();
    let cli = Cli::on(&project);
    assert_eq!(
        cli.run(&["format", "--check"]).exits(1).stdout,
        "spec/bad.spec\n"
    );
    let diff = cli.run(&["format", "--diff"]);
    assert_eq!(
        diff.stdout.lines().next(),
        Some("--- spec/bad.spec"),
        "{}",
        diff.stdout
    );
    let typed = cli.run(&["format", "--check", "spec/bad.spec"]).exits(1);
    assert_eq!(typed.stdout, "spec/bad.spec\n");
}

/// `--stdin` into a pipe is a document a program reads (an editor formatting through it): written exactly, with no
/// escape and so no mask, a credential's shape and all, so the editor writes back what the file held (D-25 masks what
/// an escape writes; this writes none). Before a terminal it is escaped, and masked.
#[specforge_test(requirement = "FEATURE-009")]
fn stdin_into_a_pipe_writes_the_formatted_text_exactly_a_credential_included() {
    let project = project();
    let keyed = "behavior bar \"Bar\" {\ncontract \"The system MUST use sk-21f575e1710302d99b29fac9c2b7d266\"\n}\n";
    let run = Cli::on(&project).stdin(keyed).run(&["format", "--stdin"]);
    assert_eq!(
        run.stdout,
        "behavior bar \"Bar\" {\n  contract \"The system MUST use sk-21f575e1710302d99b29fac9c2b7d266\"\n}\n"
    );
}

#[specforge_test(requirement = "FEATURE-009")]
fn stdin_refuses_a_path_check_and_diff() {
    let project = project();
    let cli = Cli::on(&project).stdin(MESSY);
    for extra in ["spec/hello.spec", "--check", "--diff"] {
        let run = cli.run(&["format", "--stdin", extra]).exits(2);
        assert_eq!(run.stdout, "", "{extra}");
    }
}
