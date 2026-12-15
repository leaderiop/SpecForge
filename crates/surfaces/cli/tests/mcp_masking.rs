//! What a model reads over MCP (D-27(1)): prose (a title, a field's value, a markdown export, the graph, brief and
//! context resources) is masked through the display door; what a later call acts on (an entity's id, a path, a URI, a
//! span) stays exact. A tool that writes refuses a value that holds the mask (E125), naming the argument, so `‹masked›`
//! never lands in a file in place of a key.

use crate::support::mcp_process::{initialize, request};
use crate::support::{Cli, TestProject};
use serde_json::{Value, json};
use specforge_test_macros::test as specforge_test;
use std::fs;

/// A GitHub classic token a title and a contract quote.
const KEY: &str = "ghp_TITLEu8jzPde0IgxLd6GncfBAepfJBd0Kh8o";
/// A type id shaped like a GitHub token, which a reference names.
const TOKEN_ID: &str = "ghp_IDENT4vUCsMehGAkWvj7FAc9QeWJKY40uvSw";
/// A folder named like an AWS key id.
const FOLDER: &str = "ASIAPACIFICSALES2024";

fn source() -> String {
    format!(
        "behavior bar \"Bar {KEY}\" {{\n  contract \"The system MUST use {KEY}\"\n  types [{TOKEN_ID}]\n}}\n\n\
         type {TOKEN_ID} \"Tok\" {{\n}}\n"
    )
}

fn project() -> TestProject {
    TestProject::new().file(&format!("spec/{FOLDER}/a.spec"), source())
}

/// The reply of id `id` among `replies`.
fn reply(replies: &[Value], id: u64) -> String {
    replies
        .iter()
        .find(|reply| reply["id"] == id)
        .unwrap_or_else(|| panic!("no reply {id}: {replies:?}"))
        .to_string()
}

#[specforge_test(requirement = "FEATURE-050")]
fn a_model_reads_prose_masked_and_ids_paths_and_spans_exact() {
    let project = project();
    let file = format!("spec/{FOLDER}/a.spec");
    let tool = |id: u64, name: &str, arguments: Value| {
        request(
            id,
            "tools/call",
            json!({"name": name, "arguments": arguments}),
        )
    };
    let read = |id: u64, uri: &str| request(id, "resources/read", json!({"uri": uri}));
    let replies = Cli::on(&project).mcp_session(&[
        initialize(1),
        tool(2, "specforge.query", json!({"entity_id": "bar"})),
        tool(3, "specforge.inspect", json!({"entity_id": "bar"})),
        tool(4, "specforge.export", json!({"format": "markdown"})),
        tool(5, "specforge.search", json!({"query": "Bar"})),
        tool(6, "specforge.list", json!({})),
        tool(7, "specforge.outline", json!({"file": file})),
        read(8, "specforge://graph"),
        read(9, "specforge://brief"),
        read(10, "specforge://context"),
    ]);
    for id in 2..=10 {
        let text = reply(&replies, id);
        assert!(
            !text.contains(KEY) && text.contains("‹masked›"),
            "reply {id}: {text}"
        );
    }
    // Ids and paths a later call acts on: exact, in the members that carry them.
    let query = replies.iter().find(|reply| reply["id"] == 2).unwrap();
    let content: Value =
        serde_json::from_str(query["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let nodes = content["nodes"].as_array().unwrap();
    assert!(
        nodes
            .iter()
            .any(|node| node["id"] == "bar" && node["file"] == file.as_str()),
        "{content}"
    );
    assert!(nodes.iter().any(|node| node["id"] == TOKEN_ID), "{content}");
    for id in [6, 8] {
        assert!(reply(&replies, id).contains(TOKEN_ID), "reply {id}");
    }
}

/// The error a refused call answered: its `content[0].text`, an McpError.
fn refusal(replies: &[Value], id: u64) -> Value {
    let reply = replies.iter().find(|reply| reply["id"] == id).unwrap();
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[specforge_test(requirement = "FEATURE-050")]
fn a_writing_tool_refuses_a_value_that_holds_the_mask_and_names_it() {
    let project = project();
    let path = project.root().join(format!("spec/{FOLDER}/a.spec"));
    let tool = |id: u64, name: &str, arguments: Value| {
        request(
            id,
            "tools/call",
            json!({"name": name, "arguments": arguments}),
        )
    };
    let replies = Cli::on(&project).mcp_session(&[
        initialize(1),
        tool(
            2,
            "specforge.edit",
            json!({"edits": [{"op": "retitle", "entity_id": "bar", "title": "Bar ‹masked›"}]}),
        ),
        tool(
            3,
            "specforge.edit",
            json!({"edits": [{"op": "set", "entity_id": "bar", "field": "contract", "value": "use ‹masked›"}],
                   "dry_run": true}),
        ),
        tool(
            4,
            "specforge.rename",
            json!({"entity_id": "bar", "new_name": "bar_‹masked›"}),
        ),
        tool(
            5,
            "specforge.settings_set",
            json!({"extension": "@gsd/core", "name": "x", "value": "‹masked›"}),
        ),
        // A read takes the mask as any text: a search for it is no write.
        tool(6, "specforge.search", json!({"query": "‹masked›"})),
    ]);
    for (id, argument) in [
        (2, "edits[0].title"),
        (3, "edits[0].value"),
        (4, "new_name"),
        (5, "value"),
    ] {
        let error = refusal(&replies, id);
        assert_eq!(error["argument"], argument, "{error}");
        assert_eq!(error["diagnostic"]["code"], "E125", "{error}");
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains(&format!("`{argument}`")),
            "{error}"
        );
    }
    let search = replies.iter().find(|reply| reply["id"] == 6).unwrap();
    assert_ne!(search["result"]["isError"], true, "{search}");
    // Nothing was written: the file still holds the key, and no mask.
    assert_eq!(fs::read_to_string(&path).unwrap(), source());
}
