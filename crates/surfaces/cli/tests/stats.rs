use crate::support::{Cli, TestProject};
use specforge_ops::testing::specs;
use specforge_test::prelude::*;

#[test]
fn stats_reports_entity_and_edge_counts() {
    let dir = TestProject::new().without_config().files(&[(
        "main.spec",
        r#"
behavior alpha "A" { contract "first" features [gamma] }
behavior beta "B" { contract "second" features [gamma] }
feature gamma "G" { problem "third" }
"#,
    )]);

    let output = Cli::on(&dir).command(&["stats"]).output().unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("3"), "should report 3 entities: {}", stdout);
    assert!(stdout.contains("2"), "should report 2 edges: {}", stdout);
}

#[test]
fn stats_on_empty_project() {
    let dir = TestProject::new()
        .without_config()
        .files(&[("main.spec", "")]);

    let output = Cli::on(&dir).command(&["stats"]).output().unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("0"), "should report 0 entities: {}", stdout);
}

#[test]
fn stats_json_format() {
    let dir = TestProject::new().without_config().files(&[(
        "main.spec",
        r#"
behavior alpha "A" { contract "first" features [gamma] }
feature gamma "G" { problem "third" }
"#,
    )]);

    let output = Cli::on(&dir)
        .command(&["stats", "--format=json"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("invalid JSON: {}\noutput: {}", e, stdout));

    assert_eq!(parsed["entity_count"], 2);
    assert_eq!(parsed["edge_count"], 1);
}

#[test]
fn stats_human_format_lists_all_kinds() {
    let dir = TestProject::new()
        .enabling(&specs::GSD)
        .file("main.spec", specs::CROSS_KIND);

    let output = Cli::on(&dir).run(&["stats"]);

    assert_eq!(output.code, 0, "{}", output.stderr);
    let stdout = &output.stdout;

    for kind in &["requirement", "milestone", "phase", "decision"] {
        assert!(
            stdout.contains(kind),
            "human stats missing kind '{}': {}",
            kind,
            stdout
        );
    }
}

#[specforge_test(requirement = "FEATURE-025")]
fn nothing_testable_is_0_percent_declared() {
    let dir = TestProject::new().without_config().files(&[
        (
            "specforge.json",
            r#"{"name":"s1","version":"0.1.0","extensions":[]}"#,
        ),
        ("main.spec", "spec \"s1\" {\n  version \"0.1.0\"\n}\n"),
        ("specforge-report.json", r#"{"results":{}}"#),
    ]);

    let json = Cli::on(&dir).run(&["stats", "--format=json"]);
    let parsed: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(parsed["testable_count"], 0, "{parsed}");
    assert_eq!(parsed["declared_pct"], 0.0, "{parsed}");

    let human = Cli::on(&dir).run(&["stats"]).stdout;
    assert!(human.contains("Declared: 0% of 0 testable"), "{human}");
}
