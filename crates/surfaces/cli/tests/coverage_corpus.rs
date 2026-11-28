//! The coverage corpus: small projects under `fixtures/coverage`, copied to a temp dir
//! before any surface reads them. Other suites read [`project`].
//!
//! fx1 holds milestone `v1.0` and two phases: `v1.0/01` lists the requirements
//! `login` and `logout`, `v1.0/02` depends on it and lists `reset_password`.
//! It loads `@code/core`, so each requirement carries its computed `proof`.

use crate::support::pairing::{mcp_calls, served};
use crate::support::{Cli, TestProject};
use serde_json::json;
use std::path::Path;

/// A scratch copy of a corpus project, so no surface writes into the repo.
pub(crate) fn project(name: &str) -> TestProject {
    TestProject::copy_of(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/coverage")
            .join(name),
    )
}

/// A project with the testing pass and a `specforge-report.json` cut off mid-write.
fn fx1_with_a_malformed_report() -> TestProject {
    TestProject::new()
        .raw_config(r#"{"name":"fx1","version":"0.1.0","spec_root":"spec","extensions":["@specforge/software","@specforge/testing","@specforge/formal","@specforge/product"]}"#)
        .file("spec/main.spec", "behavior login \"Log in\" {\n  contract \"The system MUST let a known user log in\"\n  verify unit \"a known user logs in\"\n}\n")
        .file(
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
