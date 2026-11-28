//! `init` judges a project's name against the kinds the extensions it enables declare, and the project it writes
//! formats and checks clean (ADR 0189).

use crate::support::{Cli, TestProject};
use specforge_test_macros::test as specforge_test;

#[specforge_test(requirement = "FEATURE-106")]
fn a_directory_named_after_a_kind_init_enables_is_refused_writing_nothing() {
    let dir = TestProject::new().without_config();
    let phase = dir.root().join("phase");
    std::fs::create_dir_all(&phase).unwrap();

    Cli::on(&dir)
        .bare_command(&["init", "--extensions", "@specforge/checks,@gsd/core"])
        .current_dir(&phase)
        .assert()
        .code(1)
        .stderr(predicates::str::contains("invalid project name 'phase'"));
    assert_eq!(std::fs::read_dir(&phase).unwrap().count(), 0);
}

#[specforge_test(requirement = "FEATURE-106")]
fn an_init_whose_version_holds_a_quote_formats_and_checks_clean() {
    let dir = TestProject::new().without_config();
    Cli::on(&dir)
        .bare_command(&[])
        .args([
            "init",
            "--name",
            "quoted",
            "--version",
            "1.0\" oops {\\q",
            "--extensions",
            "@specforge/checks,@gsd/core",
        ])
        .current_dir(dir.root())
        .assert()
        .success();
    for command in [&["format", "--check"][..], &["check"][..]] {
        let run = Cli::on(&dir)
            .bare_command(&[])
            .args(command)
            .current_dir(dir.root())
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{command:?}:\n{}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr),
        );
    }
}
