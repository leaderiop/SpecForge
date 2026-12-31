//! C11-02 acceptance: orphaned test records surface a W097 instead of dropping
//! silently. The stray records are the host's: `analyze` reads the report and finds them
//! before any pass runs. `analyze` has no proof-coverage gate (ADR 0394): `--min` is refused.

use crate::support::{Cli, TestProject};
use specforge_test_macros::test as specforge_test;
use std::path::Path;

/// A `@gsd/core` project with one entity `widget` (a milestone, the kind with no required field), its
/// sources under `src/`.
pub(crate) fn seeded() -> TestProject {
    TestProject::new()
        .raw_config(
            r#"{"name":"cov","spec_root":"src","extensions":["@specforge/checks","@gsd/core"]}"#,
        )
        .file("src/a.spec", "milestone widget \"Widget\" {\n}\n")
}

/// The gate is gone, not ignored: a CI job still passing `--min` fails loudly (clap, exit 2).
#[test]
fn min_is_an_unknown_argument() {
    let tmp = seeded();
    let out = Cli::on(&tmp)
        .command(&["analyze", "--min", "50"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("unexpected argument '--min'"), "{stderr}");
}

#[specforge_test(requirement = "FEATURE-128")]
fn stray_test_records_warn_with_suggestion() {
    let tmp = seeded();
    // Report proves "widget" and orphans "wodget" (typo of widget).
    let report = r#"{"runner":"r","results":{"widget":{"tests":[{"name":"w","status":"passed"}]},"wodget":{"tests":[{"name":"x","status":"passed"}]}}}"#;
    tmp.write("specforge-report.json", report);
    let out = Cli::on(&tmp)
        .command(&[
            "analyze",
            "--test-results",
            tmp.root().join("specforge-report.json").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("W097"), "orphan warning emitted: {stderr}");
    assert!(stderr.contains("wodget"), "names the orphaned id: {stderr}");
    assert!(
        stderr.contains("widget") && stderr.contains("did you mean"),
        "suggests the close match: {stderr}"
    );
    // Warnings do not fail the run.
    assert!(out.status.success(), "orphan warnings don't gate: {stderr}");
}

fn write_report(path: &Path, ids: &[&str]) {
    let results: serde_json::Map<String, serde_json::Value> = ids
        .iter()
        .map(|id| {
            (
                id.to_string(),
                serde_json::json!({"tests": [{"name": "t", "status": "passed", "verify": "widget valid"}]}),
            )
        })
        .collect();
    let doc = serde_json::json!({"runner": "r", "results": results});
    std::fs::write(path.join("specforge-report.json"), doc.to_string()).unwrap();
}

fn analyze_json(project: &TestProject, strict: bool) -> (Option<i32>, serde_json::Value) {
    let mut args = vec!["analyze", "--format", "json"];
    if strict {
        args.push("--strict");
    }
    let out = Cli::on(project).command(&args).output().unwrap();
    let doc = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    (out.status.code(), doc)
}

#[specforge_test(requirement = "FEATURE-128")]
fn json_carries_stray_records_only_when_records_exist() {
    let tmp = seeded();
    write_report(tmp.root(), &["widget"]);
    let (_, clean) = analyze_json(&tmp, false);
    assert!(clean.get("stray_records").is_none(), "{clean}");

    write_report(tmp.root(), &["widget", "wodget"]);
    let (_, doc) = analyze_json(&tmp, false);
    assert_eq!(
        doc["stray_records"],
        serde_json::json!([{"entity_id": "wodget", "near": "widget"}]),
        "{doc}"
    );
}

#[specforge_test(requirement = "FEATURE-128")]
fn strict_leaves_stray_records_alone() {
    let tmp = seeded();
    write_report(tmp.root(), &["widget", "wodget"]);
    let (lax_code, lax) = analyze_json(&tmp, false);
    let (strict_code, strict) = analyze_json(&tmp, true);
    assert_eq!(lax_code, strict_code);
    assert_eq!(lax["ok"], strict["ok"]);
    assert_eq!(lax["stray_records"], strict["stray_records"]);
}
