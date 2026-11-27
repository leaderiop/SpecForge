//! Coverage characterization corpus.
//!
//! Pins what the `@specforge/testing:coverage` pass (run through `analyze`),
//! `stats` and the MCP coverage views report
//! today on one small project (`fixtures/coverage/fx1`) and on the frozen
//! pre-migration todo-app, `fixtures/todo-app`. The surfaces disagree; each disagreement is marked
//! with the step that removes it, and that step turns the assertion red on
//! purpose and rewrites it.
//!
//! fx1 holds:
//! - `login`: one obligation, proven by a passing test that names it;
//! - `logout`: no obligation, one passing test;
//! - `reset_password`: one obligation, named by its test only up to case
//!   (the slug matches, the text does not);
//! - `Status`: a union type;
//! - `Payload`: a struct field named `verify` *and* a verify statement the
//!   passing test names;
//! - `signin`: a feature (not testable) with one passing, unnamed test;
//! - `no_lost_login`: a formal property with one obligation and no test.
//!
//! The `*_today` tests prove no spec obligation (they pin current behavior,
//! bugs included), so they carry no `specforge_test` link.

use crate::support::pairing::{mcp_calls, served};
use crate::support::{Cli, TestProject};
use serde_json::{Value, json};
use specforge_mcp::testing::Served;
use specforge_test_macros::test as specforge_test;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn fixture_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/coverage")
        .join(name)
}

/// A scratch copy of a corpus project, so no surface writes into the repo.
pub(crate) fn project(name: &str) -> TestProject {
    TestProject::copy_of(fixture_dir(name))
}

/// A scratch copy of the frozen pre-migration todo-app, `fixtures/todo-app`.
fn todo_app() -> TestProject {
    TestProject::copy_of(specforge_repo_root::repo_root().join("fixtures/todo-app"))
}

/// The `@specforge/testing:coverage` pass of
/// `analyze @specforge/testing:coverage --format json`.
pub(crate) fn testing_coverage_pass(project: &TestProject) -> Value {
    let out = Cli::on(project)
        .command(&["analyze", "@specforge/testing:coverage", "--format", "json"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let doc: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("analyze --json is not JSON ({e}): {stdout}"));
    doc["passes"]
        .as_array()
        .and_then(|passes| {
            passes
                .iter()
                .find(|p| p["pass"] == "@specforge/testing:coverage")
        })
        .cloned()
        .unwrap_or_else(|| panic!("no coverage pass: {doc}"))
}

/// Each finding of a pass as `(code, message)`, sorted.
fn findings(pass: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = pass["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["code"].as_str().unwrap().to_string(),
                f["message"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    out.sort();
    out
}

pub(crate) fn stats(project: &TestProject) -> Value {
    let out = Cli::on(project)
        .command(&["stats", "--format", "json"])
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stats is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

/// `specforge.coverage` rows as `id -> (status, obligations)`.
pub(crate) fn coverage_rows(content: &Value) -> BTreeMap<String, (String, u64)> {
    content["entities"]
        .as_array()
        .unwrap_or_else(|| panic!("coverage is not an array: {content}"))
        .iter()
        .map(|row| {
            (
                row["entity_id"].as_str().unwrap().to_string(),
                (
                    row["status"].as_str().unwrap().to_string(),
                    row["obligations"].as_u64().unwrap(),
                ),
            )
        })
        .collect()
}

#[test]
fn fx1_testing_coverage_pass_today() {
    let tmp = project("fx1");
    let pass = testing_coverage_pass(&tmp);
    let summary = &pass["summary"];

    // Testable: login, logout, reset_password and Payload, as in stats.
    // The formal property accepts verify statements but its kind is not
    // testable (S4); the union Status owes no obligations (D2-b, S10).
    assert_eq!(summary["testable_total"], 4, "{summary}");
    assert_eq!(summary["testable_exempt"], 1, "{summary}");
    assert_eq!(summary["testable_declared"], 3, "{summary}");
    assert_eq!(summary["obligations"], 4, "{summary}");
    assert_eq!(
        summary["test_results"]["obligations_proven"], 2,
        "{summary}"
    );
    // login and Payload. logout and the feature signin have passing tests
    // but no obligation, so nothing proves them (D2-a, S10).
    assert_eq!(
        summary["discharge_funnel"]["entities_proven"], 2,
        "{summary}"
    );
    assert_eq!(summary["testable_proven"], 2, "{summary}");

    let expected: Vec<(String, String)> = [
        ("A001", "behavior 'logout' declares no verify obligations"),
        (
            "A015",
            "behavior 'reset_password' has 1 obligation(s) no passing test proves: \"Reset link expires after one hour\"",
        ),
        (
            "A015",
            "property 'no_lost_login' has 1 obligation(s) no passing test proves: \"no login is lost\"",
        ),
        (
            "A016",
            "tests name obligation(s) behavior 'reset_password' does not declare: \"reset link expires after one hour\"",
        ),
    ]
    .iter()
    .map(|(c, m)| (c.to_string(), m.to_string()))
    .collect();
    assert_eq!(findings(&pass), expected);
}

#[test]
fn fx1_stats_today() {
    let tmp = project("fx1");
    let stats = stats(&tmp);
    // Testable kinds: behavior and type (5 entities, less the union
    // Status, D2-b); the property is not.
    assert_eq!(stats["testable_count"], 4, "{stats}");
    // login, reset_password and Payload (its statement sits behind a struct
    // field named `verify`, S2); the property's kind is not testable.
    assert_eq!(stats["declared_count"], 3, "{stats}");
    assert!(stats.get("verified_count").is_none(), "{stats}");
    assert_eq!(stats["declared_pct"], 75.0, "{stats}");
}

#[test]
fn fx1_mcp_coverage_today() {
    let mut tmp = served(project("fx1"));
    let results = mcp_calls(
        &mut tmp,
        &[
            json!({"name": "specforge.coverage", "arguments": {}}),
            json!({"name": "specforge.inspect", "arguments": {"entity_id": "Payload"}}),
            json!({"name": "specforge.stats", "arguments": {}}),
        ],
    );

    let rows = coverage_rows(&results[0]);
    let row = |status: &str, obligations: u64| (status.to_string(), obligations);
    // The union Status owes nothing: it does not count toward coverage, so
    // the unfiltered view leaves it out, as stats does.
    let expected: BTreeMap<String, (String, u64)> = [
        // Payload's statement sits behind its `verify` struct field (S2).
        // Their passing tests prove nothing on the host (ADR 0394 D5).
        ("Payload", row("uncovered", 1)),
        ("login", row("uncovered", 1)),
        ("logout", row("uncovered", 0)),
        ("reset_password", row("uncovered", 1)),
    ]
    .into_iter()
    .map(|(id, r)| (id.to_string(), r))
    .collect();
    assert_eq!(rows, expected, "{}", results[0]);

    let inspect = &results[1];
    // `testable` is the kind's; `declared` the entity's own (D2-d, S10).
    assert_eq!(inspect["testable"], true, "{inspect}");
    assert_eq!(inspect["declared"], true, "{inspect}");
    assert_eq!(
        inspect["verify_declarations"],
        json!([{"kind": "unit", "text": "Payload schema is valid"}]),
        "{inspect}"
    );
    assert_eq!(inspect["coverage_status"], "uncovered", "{inspect}");

    assert_eq!(results[2]["declared_pct"], 75.0, "{}", results[2]);
}

#[test]
fn todo_app_analyze_and_stats_today() {
    let example = todo_app();
    let pass = testing_coverage_pass(&example);
    // The same 16 testable entities stats counts; the formal property
    // no_lost_completion is not testable (S4), and the failure mode
    // lost_task and the union TaskStatus owe no obligations (D2-b, S10).
    assert_eq!(pass["summary"]["testable_total"], 16, "{}", pass["summary"]);
    assert_eq!(pass["summary"]["testable_exempt"], 2, "{}", pass["summary"]);
    let a001: Vec<String> = findings(&pass)
        .into_iter()
        .filter(|(code, _)| code == "A001")
        .map(|(_, message)| message)
        .collect();
    assert!(a001.is_empty(), "{a001:?}");

    let stats = stats(&example);
    assert_eq!(stats["testable_count"], 16, "{stats}");
    assert_eq!(stats["declared_count"], 16, "{stats}");
}

/// MCP `specforge.coverage` lists the entities the testing coverage pass counts,
/// and covers none: the host proves nothing from recorded tests (ADR 0394 D5).
fn assert_mcp_coverage_matches_the_testing_pass(served: &mut Served) {
    let pass = testing_coverage_pass(served.project());
    let report: Value = std::fs::read_to_string(served.root().join("specforge-report.json"))
        .map(|raw| serde_json::from_str(&raw).unwrap())
        .unwrap_or(Value::Null);
    assert!(report.is_object(), "the corpus records tests");
    let rows = coverage_rows(
        &mcp_calls(
            served,
            &[json!({"name": "specforge.coverage", "arguments": {}})],
        )[0],
    );
    // MCP lists the entities that count toward coverage, as the testing pass counts
    // them.
    let summary = &pass["summary"];
    assert_eq!(
        rows.len() as u64,
        summary["testable_total"].as_u64().unwrap(),
        "MCP lists the testable entities the testing pass counts"
    );
    assert!(
        rows.values().all(|(status, _)| status == "uncovered"),
        "{rows:?}"
    );
}

#[specforge_test(requirement = "FEATURE-064")]
fn mcp_coverage_matches_the_testing_coverage_pass() {
    assert_mcp_coverage_matches_the_testing_pass(&mut served(project("fx1")));
    assert_mcp_coverage_matches_the_testing_pass(&mut served(todo_app()));
}

/// `specforge.coverage {}` lists exactly the entities `specforge stats`
/// counts as testable, and covers none (ADR 0394 D5).
fn assert_mcp_coverage_rows_are_what_stats_counts(served: &mut Served) {
    let results = mcp_calls(
        served,
        &[
            json!({"name": "specforge.coverage", "arguments": {}}),
            json!({"name": "specforge.coverage", "arguments": {"status_filter": "covered"}}),
        ],
    );
    let stats = stats(served.project());
    assert_eq!(
        results[0]["entities"].as_array().unwrap().len() as u64,
        stats["testable_count"].as_u64().unwrap(),
        "{}",
        results[0]
    );
    assert!(
        results[0]["entities"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["status"] != "exempt" && row["status"] != "not_testable")
    );
    assert_eq!(results[1]["entities"], json!([]), "{}", results[1]);
}

#[specforge_test(requirement = "FEATURE-064")]
fn mcp_coverage_rows_are_what_stats_counts() {
    assert_mcp_coverage_rows_are_what_stats_counts(&mut served(project("fx1")));
    assert_mcp_coverage_rows_are_what_stats_counts(&mut served(todo_app()));
}

#[specforge_test(requirement = "FEATURE-025")]
fn stats_reports_the_declared_percentage() {
    let tmp = project("fx1");
    let stats = stats(&tmp);
    // 3 of the 4 testable entities declare obligations.
    assert_eq!(stats["declared_count"], 3, "{stats}");
    assert_eq!(stats["declared_pct"], 75.0, "{stats}");
    assert!(stats.get("coverage_pct").is_none(), "{stats}");

    let human = Cli::on(&tmp).run(&["stats"]).stdout;
    assert!(human.contains("Declared: 75% of 4 testable"), "{human}");
    assert!(!human.contains("Proven"), "{human}");
}

#[specforge_test(requirement = "FEATURE-064")]
fn mcp_stats_reports_the_declared_percentage() {
    let stats = &mcp_calls(
        &mut served(project("fx1")),
        &[json!({"name": "specforge.stats", "arguments": {}})],
    )[0];
    assert_eq!(stats["declared_pct"], 75.0, "{stats}");

    // Stats reads no report: one that can't be read does not fail it.
    let bad = fx1_with_a_malformed_report();
    let result = &mcp_calls(
        &mut served(bad),
        &[json!({"name": "specforge.stats", "arguments": {}})],
    )[0];
    assert!(result.get("isError").is_none(), "{result}");
    assert_eq!(result["declared_pct"], 75.0, "{result}");
}

/// fx1 with a `specforge-report.json` cut off mid-write.
fn fx1_with_a_malformed_report() -> TestProject {
    project("fx1").file(
        "specforge-report.json",
        r#"{"runner": "fixture", "results": {"login": {"tests": ["#,
    )
}

#[test]
fn fx1_malformed_report_is_an_error_on_analyze_only() {
    let tmp = fx1_with_a_malformed_report();

    // CLI: exit 2, naming the file.
    let out = Cli::on(&tmp).run(&["analyze", "@specforge/testing:coverage"]);
    assert_eq!(out.code, 2);
    let stderr = out.stderr;
    assert!(
        stderr.contains("invalid test results") && stderr.contains("specforge-report.json"),
        "{stderr}"
    );

    // MCP: analyze is an isError result carrying the McpError (S5, D2-e);
    // the read views and the review prompt read no report (ADR 0394 D5).
    let results = mcp_calls(
        &mut served(tmp),
        &[
            json!({"name": "specforge.coverage", "arguments": {}}),
            json!({"name": "specforge.inspect", "arguments": {"entity_id": "login"}}),
            json!({"name": "specforge.query",
                   "arguments": {"entity_id": "login", "include_coverage": true}}),
            json!({"name": "specforge.analyze", "arguments": {"pass": "@specforge/testing:coverage"}}),
            json!({"method": "prompts/get",
                   "params": {"name": "specforge://prompts/review", "arguments": {}}}),
        ],
    );
    for result in &results[..3] {
        assert!(result.get("isError").is_none(), "{result}");
    }
    let error = &results[3]["isError"];
    assert_eq!(error["code"], "schema_mismatch", "{}", results[3]);
    assert_eq!(error["tool"], "specforge.analyze", "{}", results[3]);
    assert_eq!(error["diagnostic"]["code"], "E045", "{}", results[3]);
    assert!(results[4].get("error").is_none(), "{}", results[4]);
}
