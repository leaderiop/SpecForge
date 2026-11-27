//! The coverage corpus: small projects under `fixtures/coverage`, copied to a temp dir
//! before any surface reads them. Other suites read [`project`].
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

use crate::support::pairing::{mcp_calls, served};
use crate::support::{Cli, TestProject};
use serde_json::{Value, json};
use specforge_mcp::testing::Served;
use specforge_test_macros::test as specforge_test;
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
