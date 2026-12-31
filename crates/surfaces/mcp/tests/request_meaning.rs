//! What a request's values mean is the operation's, so each refusal reads the same on the wire (ADR 0101): the
//! code and the argument it is about. The pairing with the CLI is `cli/tests/request_pairs.rs`. An argument that
//! names an entity, or counts hops from one, is refused the same way.

use crate::support::*;
use serde_json::{Value, json};
use specforge_test::prelude::*;

/// A server over a project with one requirement, `login`, and `@rust/test` with its real peers (a collector).
fn served() -> Served {
    TestProject::new()
        .enabling(&[
            "@specforge/checks",
            "@gsd/core",
            "@code/core",
            "@rust/cargo",
            "@rust/source",
            "@rust/test",
        ])
        .file(
            "app.spec",
            "requirement login \"Log in\" {\n  text \"Users MUST log in\"\n  category \"auth\"\n  tier v2\n}\n",
        )
        .serve_components()
}

/// A server over `@test/ext`'s testable `behavior login`: no surviving builtin declares a testable kind, and
/// coverage rows are testable entities.
fn served_testable() -> Served {
    TestProject::new()
        .file("app.spec", "behavior login \"Log in\" {\n}\n")
        .serve(&[TestExtension::software()])
}

/// The refused tool call's error: its code, the argument it names, and its diagnostic's code (`None`: not asserted).
fn assert_refused(reply: &Value, argument: &str, diagnostic: Option<&str>) {
    let error = crate::tool_errors::mcp_error(reply);
    assert_eq!(error["code"], "invalid_input", "{error}");
    assert_eq!(error["argument"], argument, "{error}");
    if let Some(diagnostic) = diagnostic {
        assert_eq!(error["diagnostic"]["code"], diagnostic, "{error}");
    }
}

#[specforge_test(requirement = "FEATURE-070")]
fn collect_refuses_auto_as_an_unknown_runner() {
    let reply = call_tool(
        &mut served(),
        "specforge.collect",
        json!({"runner": "auto"}),
    );
    assert_refused(&reply, "runner", Some("E058"));
}

#[specforge_test(requirement = "FEATURE-064")]
fn trace_refuses_an_entity_with_a_plan_on_plan() {
    let reply = call_tool(
        &mut served(),
        "specforge.trace",
        json!({"entity_id": "ghost", "plan": agent_plan(&["login"])}),
    );
    assert_refused(&reply, "plan", None);
}

#[specforge_test(requirement = "FEATURE-071")]
fn trace_prompt_refuses_an_entity_with_a_plan_on_plan() {
    let reply = call(
        &mut served(),
        "prompts/get",
        json!({"name": "specforge://prompts/trace", "arguments": {
            "entity_id": "ghost", "plan": agent_plan(&["login"]).to_string()}}),
    );
    assert_eq!(reply["error"]["code"], -32602, "{reply}");
    assert_eq!(reply["error"]["data"]["code"], "invalid_input", "{reply}");
    assert_eq!(reply["error"]["data"]["argument"], "plan", "{reply}");
}

#[specforge_test(requirement = "FEATURE-064")]
fn export_refuses_both_schema_flags_on_with_schema() {
    let reply = call_tool(
        &mut served(),
        "specforge.export",
        json!({"format": "graph", "with_schema": true, "no_schema": true}),
    );
    assert_refused(&reply, "with_schema", None);
}

/// A server over an empty workspace, for the calls that create a project.
fn workspace() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    specforge_mcp::McpServer,
) {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().join("workspace");
    std::fs::create_dir_all(&root).unwrap();
    let mut server = specforge_mcp::McpServer::with_project_root(root.clone());
    call(&mut server, "initialize", json!({}));
    (dir, root, server)
}

#[specforge_test(requirement = "FEATURE-068")]
fn init_reads_a_comma_string_as_add_extension_does() {
    let (_dir, root, mut server) = workspace();
    let reply = call_tool(
        &mut server,
        "specforge.init",
        json!({"path": "created", "extensions": ["@gsd/core,@specforge/checks"]}),
    );
    assert_refused(&reply, "extensions", Some("E054"));
    assert!(!root.join("created").exists());
}

#[specforge_test(requirement = "FEATURE-134")]
fn add_extension_reads_a_comma_string_as_one_specifier() {
    let reply = call_tool(
        &mut served(),
        "specforge.add_extension",
        json!({"specifiers": ["@gsd/core,@specforge/checks"]}),
    );
    assert_refused(&reply, "specifiers", Some("E054"));
}

#[test]
fn coverage_refuses_an_entity_the_graph_lacks_on_entity_id() {
    let reply = call_tool(
        &mut served(),
        "specforge.coverage",
        json!({"entity_id": "logn"}),
    );
    let error = crate::tool_errors::mcp_error(&reply);
    assert_eq!(error["code"], "entity_not_found", "{error}");
    assert_eq!(error["argument"], "entity_id", "{error}");
    assert_eq!(error["diagnostic"]["code"], "E003", "{error}");
    assert!(
        error.to_string().contains("did you mean 'login'?"),
        "{error}"
    );
}

#[test]
fn coverage_kind_reports_i020_and_narrows_an_entity_id() {
    let mut served = served_testable();
    let reply = call_tool(
        &mut served,
        "specforge.coverage",
        json!({"kind": "behaviour"}),
    );
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    assert_eq!(
        reply["result"]["structuredContent"]["entities"],
        json!([]),
        "{reply}"
    );
    assert_eq!(
        reply["result"]["_meta"]["diagnostics"][0]["code"], "I020",
        "{reply}"
    );
    let reply = call_tool(
        &mut served,
        "specforge.coverage",
        json!({"entity_id": "login", "kind": "invariant"}),
    );
    assert_eq!(
        reply["result"]["structuredContent"]["entities"],
        json!([]),
        "{reply}"
    );
    let reply = call_tool(
        &mut served,
        "specforge.coverage",
        json!({"entity_id": "login", "kind": "behavior"}),
    );
    let rows = &reply["result"]["structuredContent"]["entities"];
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{reply}");
    assert_eq!(rows[0]["entity_id"], "login", "{reply}");
}

#[test]
fn search_refuses_a_referenced_entity_the_graph_lacks_on_references() {
    let reply = call_tool(
        &mut served(),
        "specforge.search",
        json!({"query": "", "references": "logn"}),
    );
    let error = crate::tool_errors::mcp_error(&reply);
    assert_eq!(error["code"], "entity_not_found", "{error}");
    assert_eq!(error["argument"], "references", "{error}");
    assert_eq!(error["diagnostic"]["code"], "E003", "{error}");
}

#[test]
fn explore_and_review_prompts_refuse_a_depth_without_an_entity() {
    for (prompt, depth) in [("explore", "1"), ("review", "2")] {
        let reply = call(
            &mut served(),
            "prompts/get",
            json!({"name": format!("specforge://prompts/{prompt}"), "arguments": {"depth": depth}}),
        );
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
        assert_eq!(reply["error"]["data"]["code"], "invalid_input", "{reply}");
        assert_eq!(reply["error"]["data"]["argument"], "entity_id", "{reply}");
    }
}
