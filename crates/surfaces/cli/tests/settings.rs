//! `specforge settings` (ADR 0288).

use crate::support::{Cli, TestProject};

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn settings_lists_value_origin_gates_raises_and_secrets() {
    // An extension the project does not load declares no setting: a project that sets one is told so (the typed
    // listing is tested over the view in `specforge-ops`, where an extension is served in process).
    let project = TestProject::new()
        .raw_config(r#"{"name": "p", "version": "0.1.0", "extensions": [], "settings": {"@x/y": {"a": 1}}}"#)
        .file("a.spec", "");
    let cli = Cli::on(&project);
    let document = cli.document(&["settings", "--all"]);
    assert_eq!(document.code, 0, "{}", document.stderr);
    assert_eq!(document.json["extensions"], serde_json::json!([]));
    assert_eq!(document.json["count"], 0);
    assert_eq!(document.json["diagnostics"][0]["code"], "W166");
    let human = cli.run(&["settings", "--extension", "@x/y"]);
    assert_eq!(human.code, 0);
    assert!(human.stdout.contains("No settings."), "{}", human.stdout);
    assert!(human.stderr.contains("W166"), "{}", human.stderr);
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn settings_fails_when_specforge_json_gets_a_setting_wrong() {
    // E086 (settings of a loaded extension that are no object) fails the run; the W166 above does not.
    let project = TestProject::new()
        .raw_config(r#"{"name": "p", "version": "0.1.0", "extensions": ["@specforge/checks"], "settings": {"@specforge/checks": 5}}"#)
        .file("a.spec", "");
    let cli = Cli::on(&project);
    let human = cli.run(&["settings"]);
    assert!(human.stderr.contains("E086"), "{}", human.stderr);
    assert_eq!(human.code, 1, "{}", human.stderr);
    let document = cli.document(&["settings"]);
    assert_eq!(document.json["diagnostics"][0]["code"], "E086");
    assert_eq!(document.code, 1);
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_builtins_setting_the_project_leaves_unset_reads_its_declared_default() {
    let project = TestProject::new()
        .raw_config(r#"{"name": "p", "version": "0.1.0", "extensions": ["@specforge/checks"]}"#)
        .file("a.spec", "");
    let document = Cli::on(&project).document(&["settings", "--extension", "@specforge/checks"]);
    assert_eq!(document.code, 0, "{}", document.stderr);
    assert_eq!(
        document.json["extensions"][0]["extension"],
        "@specforge/checks"
    );
    let files = document.json["extensions"][0]["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "families.files")
        .cloned()
        .expect("@specforge/checks declares families.files");
    assert_eq!(files["default"], true, "{files}");
    assert_eq!(files["value"], true, "{files}");
    assert_eq!(files["origin"], "default", "{files}");
}
