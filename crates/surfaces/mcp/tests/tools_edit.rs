//! `specforge.edit`: a list of typed edits, validated and written all or nothing (ADR 0151).

use crate::support::*;
use serde_json::{Value, json};
use specforge_mcp::McpServer;
use specforge_test::prelude::*;

/// The manifest's extensions: `@gsd/core` with its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];
/// A v2 requirement, which a phase may list or not (no gsd/E101).
const TOKENS: &str = "requirement TOKEN-01 \"Tokens are unique\" {\n  text     \"Token ids MUST be unique\"\n  \
                      category \"Auth\"\n  tier     v2\n}\n";
/// Phase `v1.0/01`, listing `TOKEN-01`, formatted as a write leaves it.
const LOGIN: &str = "milestone v1.0 \"One\" {\n}\n\nphase 01 \"Log in\" {\n  milestone        v1.0\n  \
                     slug             \"login\"\n  goal             \"The system MUST issue a token\"\n  \
                     requirements     [TOKEN-01]\n  \
                     success_criteria [\"A token is issued\", \"A token expires\"]\n}\n";

fn served() -> (Served, std::path::PathBuf) {
    let server = TestProject::new()
        .enabling(GSD)
        .file("spec/tokens.spec", TOKENS)
        .file("spec/login.spec", LOGIN)
        .serve_components();
    let root = server.root().to_path_buf();
    (server, root)
}

fn edit(server: &mut McpServer, args: Value) -> Value {
    let resp = call_tool(server, "specforge.edit", args);
    serde_json::from_str(&tool_text(&resp)).unwrap_or_else(|_| panic!("{resp}"))
}

fn read(root: &std::path::Path, file: &str) -> String {
    std::fs::read_to_string(root.join(file)).unwrap()
}

#[specforge_test(requirement = "FEATURE-068")]
fn edit_applies_a_list_all_or_nothing() {
    let (mut server, root) = served();
    // A new requirement and a link to it, in one call: neither could be made alone.
    let reply = edit(
        &mut server,
        json!({"edits": [
            {"op": "create", "kind": "requirement", "id": "TOKEN-02", "title": "Tokens are fresh",
             "file": "spec/tokens.spec", "fields": {"text": "Tokens MUST expire", "category": "Auth", "tier": "v2"}},
            {"op": "link", "entity_id": "v1.0/01", "field": "requirements", "target": "TOKEN-02"},
        ]}),
    );
    assert_eq!(reply["entities"], json!(["01", "TOKEN-02"]), "{reply}");
    assert_eq!(
        reply["affected_files"],
        json!(["spec/login.spec", "spec/tokens.spec"]),
        "{reply}"
    );
    assert!(read(&root, "spec/login.spec").contains("requirements     [TOKEN-01, TOKEN-02]"));
    assert!(read(&root, "spec/tokens.spec").contains("requirement TOKEN-02"));
    assert!(server.state().graph().node("TOKEN-02").is_some());

    // The second edit adds an error: the first is not written either.
    let before = (
        read(&root, "spec/login.spec"),
        read(&root, "spec/tokens.spec"),
    );
    let resp = call_tool(
        &mut server,
        "specforge.edit",
        json!({"edits": [
            {"op": "set", "entity_id": "v1.0/01", "field": "goal", "value": "The system MUST do more"},
            {"op": "link", "entity_id": "v1.0/01", "field": "requirements", "target": "NOPE-01"},
        ]}),
    );
    let error = crate::tool_errors::mcp_error(&resp);
    assert_eq!(error["diagnostic"]["code"], "E080", "{error}");
    assert_eq!(error["data"]["diagnostics"][0]["code"], "E003", "{error}");
    assert_eq!(
        before,
        (
            read(&root, "spec/login.spec"),
            read(&root, "spec/tokens.spec")
        )
    );
}

#[specforge_test(requirement = "FEATURE-068")]
fn edit_with_dry_run_writes_nothing_and_returns_the_diff() {
    let (mut server, root) = served();
    let reply = edit(
        &mut server,
        json!({"edits": [{"op": "retitle", "entity_id": "v1.0/01", "title": "Sign in"}], "dry_run": true}),
    );
    assert_eq!(reply["dry_run"], true, "{reply}");
    assert!(
        reply["diff"]
            .as_str()
            .unwrap()
            .contains("+phase 01 \"Sign in\""),
        "{reply}"
    );
    assert!(reply.get("files_written").is_none(), "{reply}");
    assert_eq!(read(&root, "spec/login.spec"), LOGIN);
}

#[test]
fn edit_refusal_names_the_edits_argument() {
    let (mut server, _root) = served();
    let resp = call_tool(
        &mut server,
        "specforge.edit",
        json!({"edits": [{"op": "set", "entity_id": "v1.0/01", "field": "slgu", "value": "x"}]}),
    );
    let error = crate::tool_errors::mcp_error(&resp);
    assert_eq!(error["code"], "invalid_input", "{error}");
    assert_eq!(error["argument"], "edits", "{error}");

    let resp = call_tool(
        &mut server,
        "specforge.edit",
        json!({"edits": [{"op": "frobnicate"}]}),
    );
    let error = crate::tool_errors::mcp_error(&resp);
    assert_eq!(error["argument"], "edits", "{error}");
    let resp = call_tool(&mut server, "specforge.edit", json!({}));
    crate::tool_errors::mcp_error(&resp);
}

#[test]
fn edit_reply_lists_files_written_and_fresh_diagnostics() {
    let (mut server, root) = served();
    let reply = edit(
        &mut server,
        json!({"edits": [{"op": "unset", "entity_id": "v1.0/01", "field": "requirements"}]}),
    );
    assert_eq!(
        reply["files_written"],
        json!(["spec/login.spec"]),
        "{reply}"
    );
    assert!(reply["diagnostics"].is_array(), "{reply}");
    assert!(!read(&root, "spec/login.spec").contains("requirements"));
}

#[test]
fn edits_may_be_given_as_a_string_holding_their_json() {
    let (mut server, root) = served();
    let edits = json!([{"op": "retitle", "entity_id": "v1.0/01", "title": "Sign in"}]).to_string();
    let reply = edit(&mut server, json!({"edits": edits}));
    assert_eq!(reply["entities"], json!(["01"]), "{reply}");
    assert!(read(&root, "spec/login.spec").contains("phase 01 \"Sign in\""));
}

#[test]
fn edit_on_another_project_by_path_leaves_the_served_one() {
    let (mut server, root) = served();
    let other = within(
        &root,
        TestProject::new()
            .enabling(GSD)
            .file("spec/login.spec", LOGIN.replace("[TOKEN-01]", "[]"))
            .file("spec/tokens.spec", TOKENS)
            .into_dir(),
    );
    let reply = edit(
        &mut server,
        json!({"path": other.path().to_str().unwrap(),
               "edits": [{"op": "link", "entity_id": "v1.0/01", "field": "requirements", "target": "TOKEN-01"}]}),
    );
    assert_eq!(
        reply["files_written"].as_array().unwrap().len(),
        1,
        "{reply}"
    );
    let written = read(other.path(), "spec/login.spec");
    assert!(written.contains("requirements     [TOKEN-01]"), "{written}");
    assert_eq!(read(&root, "spec/login.spec"), LOGIN);
}

#[specforge_test(requirement = "FEATURE-068")]
fn specforge_edit_of_a_list_that_cancels_out_writes_and_names_nothing() {
    let (mut server, root) = served();
    let reply = edit(
        &mut server,
        json!({"edits": [
            {"op": "create", "kind": "requirement", "id": "TOKEN-03", "title": "Tokens are new",
             "file": "spec/new.spec", "fields": {"text": "Tokens MUST be new", "category": "Auth", "tier": "v2"}},
            {"op": "delete", "entity_id": "TOKEN-03"},
        ]}),
    );
    assert_eq!(reply["files_written"], json!([]), "{reply}");
    assert_eq!(reply["entities"], json!([]), "{reply}");
    assert_eq!(reply["affected_files"], json!([]), "{reply}");
    assert!(!root.join("spec/new.spec").exists());
    assert_eq!(
        events(&server, "mcp_mutation_completed"),
        [completed("specforge.edit", 0, 0, true)]
    );
}
