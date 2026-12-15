//! What a model reads over MCP is typed where each value is made (D-28(1)): a member a later call or a program acts on
//! (an id, a path, an edit and the text it writes, a did-you-mean, an old and a new name) is data, exact whatever it is
//! called, and every other text is prose, masked, whatever it is called, a `.spec` field named `name` included. A
//! write refuses only the distinctive mask `‹masked›` (D-28(2)), in a value or an object's key; the DOT export a model
//! reads draws each entity under a generated id with its label masked (D-28(4)).

use crate::support::mcp_process::{initialize, request};
use crate::support::{Cli, TestProject};
use serde_json::{Value, json};
use specforge_test_macros::test as specforge_test;
use std::fs;

/// A GitHub classic token a title and a contract quote.
const KEY: &str = "ghp_TITLEu8jzPde0IgxLd6GncfBAepfJBd0Kh8o";
/// A type id shaped like a GitHub token.
const TOKEN_ID: &str = "ghp_IDENT4vUCsMehGAkWvj7FAc9QeWJKY40uvSw";
/// The same id one letter off: a reference that resolves to nothing, whose fix names [`TOKEN_ID`].
const TYPO: &str = "ghp_IDENT4vUCsMehGAkWvj7FAc9QeWJKY40uvSX";
/// A second type id shaped like a token, which a mask would write the same as [`TOKEN_ID`].
const OTHER_ID: &str = "ghp_OTHER4vUCsMehGAkWvj7FAc9QeWJKY40uvSw";
/// A new name shaped like a token.
const NEW_ID: &str = "ghp_NEWID4vUCsMehGAkWvj7FAc9QeWJKY40uvSw";
/// A folder named like an AWS key id.
const FOLDER: &str = "ASIAPACIFICSALES2024";

fn source() -> String {
    format!(
        "behavior bar \"Bar {KEY}\" {{\n  contract \"The system MUST use {KEY}\"\n  types [{TYPO}]\n}}\n\n\
         behavior baz \"Baz\" {{\n  types [{TOKEN_ID}, {OTHER_ID}]\n}}\n\n\
         type {TOKEN_ID} \"Tok\" {{\n}}\n\ntype {OTHER_ID} \"Other\" {{\n}}\n"
    )
}

fn file() -> String {
    format!("spec/{FOLDER}/a.spec")
}

fn project() -> TestProject {
    TestProject::new().file(&file(), source())
}

fn tool(id: u64, name: &str, arguments: Value) -> String {
    request(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    )
}

/// The reply of id `id` among `replies`.
fn reply(replies: &[Value], id: u64) -> &Value {
    replies
        .iter()
        .find(|reply| reply["id"] == id)
        .unwrap_or_else(|| panic!("no reply {id}: {replies:?}"))
}

/// A tool's reply as the model reads it: the JSON its first text block holds.
fn answer(replies: &[Value], id: u64) -> Value {
    let reply = reply(replies, id);
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("reply {id}: {reply}"));
    serde_json::from_str(text).unwrap_or_else(|e| panic!("reply {id}: {e}: {text}"))
}

/// Every member a later call acts on is exact: a suggested fix's edit, a did-you-mean, a reference's ids, a rename's
/// old and new names and its edits, an edit's entities, files and diff, whatever the member is called; the prose
/// around them (a fix's title, a message) masked.
#[specforge_test(requirement = "FEATURE-050")]
fn a_model_acts_on_every_id_path_and_edit_exactly() {
    let project = project();
    let path = project.root().join(file());
    let replies = Cli::on(&project).mcp_session(&[
        initialize(1),
        tool(2, "specforge.suggest_fixes", json!({})),
        tool(3, "specforge.validate", json!({})),
        tool(4, "specforge.find_references", json!({"entity_id": TOKEN_ID})),
        tool(
            5,
            "specforge.rename",
            json!({"entity_id": TOKEN_ID, "new_name": "tok_renamed", "dry_run": true}),
        ),
        tool(
            6,
            "specforge.rename",
            json!({"entity_id": "baz", "new_name": NEW_ID, "dry_run": true}),
        ),
        tool(
            7,
            "specforge.edit",
            json!({"edits": [{"op": "retitle", "entity_id": TOKEN_ID, "title": "T"}], "dry_run": true}),
        ),
        tool(
            8,
            "specforge.edit",
            json!({"edits": [{"op": "retitle", "entity_id": OTHER_ID, "title": "Other two"}]}),
        ),
    ]);
    let fixes = answer(&replies, 2);
    let fix = &fixes["fixes"][0];
    assert_eq!(fix["edits"][0]["new_text"], TOKEN_ID, "{fixes}");
    assert_eq!(fix["edits"][0]["file_path"], file(), "{fixes}");
    assert_eq!(fix["title"], "Replace with '‹masked›'", "{fixes}");
    let validated = answer(&replies, 3);
    let unresolved = validated
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "E003")
        .unwrap_or_else(|| panic!("{validated}"));
    assert_eq!(unresolved["data"]["did_you_mean"], TOKEN_ID, "{unresolved}");
    assert_eq!(unresolved["data"]["target"], TYPO, "{unresolved}");
    assert!(
        !unresolved["message"].as_str().unwrap().contains(TYPO),
        "{unresolved}"
    );
    let references = answer(&replies, 4);
    assert_eq!(
        references["locations"][0]["referenced_entity_id"], TOKEN_ID,
        "{references}"
    );
    let renamed = answer(&replies, 5);
    assert_eq!(renamed["old_name"], TOKEN_ID, "{renamed}");
    assert_eq!(renamed["affected_files"], json!([file()]), "{renamed}");
    let renamed = answer(&replies, 6);
    assert_eq!(renamed["new_name"], NEW_ID, "{renamed}");
    assert_eq!(renamed["edits"][0]["new_text"], NEW_ID, "{renamed}");
    let edited = answer(&replies, 7);
    assert_eq!(edited["entities"], json!([TOKEN_ID]), "{edited}");
    let diff = edited["diff"].as_str().unwrap();
    assert!(
        diff.contains(&format!("--- {}\n+++ {}\n", file(), file())) && diff.contains(TOKEN_ID),
        "{diff}"
    );
    let edited = answer(&replies, 8);
    assert_eq!(edited["affected_files"], json!([file()]), "{edited}");
    assert!(
        fs::read_to_string(&path).unwrap().contains("\"Other two\""),
        "the real edit wrote"
    );
}

/// A `.spec` field's value is prose whatever the field is called: `@gsd/core`'s project `name` holds a key, masked in
/// every reply that quotes it, while the ids a later call names stay exact.
#[specforge_test(requirement = "FEATURE-050")]
fn a_spec_field_named_name_is_prose_to_a_model() {
    let project = TestProject::new()
        .raw_config(r#"{"extensions": ["@specforge/checks", "@gsd/core"]}"#)
        .file(
            "spec/project.spec",
            format!(
                "project taskboard \"Taskboard\" {{\n  name \"Taskboard {KEY}\"\n  what \"A small board\"\n  \
                 core_value \"A task is never lost\"\n}}\n"
            ),
        );
    let read = |id: u64, uri: &str| request(id, "resources/read", json!({"uri": uri}));
    let replies = Cli::on(&project).mcp_session(&[
        initialize(1),
        tool(2, "specforge.query", json!({"entity_id": "taskboard"})),
        tool(3, "specforge.inspect", json!({"entity_id": "taskboard"})),
        tool(4, "specforge.export", json!({"format": "graph"})),
        tool(5, "specforge.export", json!({"format": "context"})),
        tool(6, "specforge.export", json!({"format": "json"})),
        read(7, "specforge://graph"),
        read(8, "specforge://context"),
    ]);
    for id in 2..=8 {
        let text = reply(&replies, id).to_string();
        assert!(
            !text.contains(KEY) && text.contains("Taskboard ‹masked›"),
            "reply {id}: {text}"
        );
        assert!(text.contains("taskboard"), "reply {id}: {text}");
    }
    let inspected = answer(&replies, 3);
    assert_eq!(inspected["entity_id"], "taskboard", "{inspected}");
    assert_eq!(
        inspected["fields"]["name"], "Taskboard ‹masked›",
        "{inspected}"
    );
}

/// A write refuses only the distinctive mask, in a value or an object's key; text that merely holds four asterisks
/// (markdown's bold, a rating, a card's mask, a glob) is written.
#[specforge_test(requirement = "FEATURE-050")]
fn a_write_refuses_only_the_mask_in_a_value_or_a_key() {
    let project = project();
    let set = |id: u64, value: Value| {
        tool(
            id,
            "specforge.edit",
            json!({"edits": [{"op": "set", "entity_id": "bar", "field": "contract", "value": value}], "dry_run": true}),
        )
    };
    let replies = Cli::on(&project).mcp_session(&[
        initialize(1),
        set(2, json!({"‹masked›": "x"})),
        set(3, json!("The system MUST show **bold****text** in the hint")),
        set(4, json!("A rating of **** (four stars) is shown")),
        set(5, json!("Mask a card as **** **** **** 1234")),
        tool(
            6,
            "specforge.edit",
            json!({"edits": [{"op": "retitle", "entity_id": "bar", "title": "Glob src/****"}], "dry_run": true}),
        ),
    ]);
    let refused = answer(&replies, 2);
    assert_eq!(refused["diagnostic"]["code"], "E125", "{refused}");
    assert_eq!(refused["argument"], "edits[0].value.‹masked›", "{refused}");
    for id in 3..=6 {
        let text = reply(&replies, id).to_string();
        assert!(!text.contains("E125"), "reply {id}: {text}");
    }
}

/// Over MCP the DOT export draws each entity under a generated id (`n0`, `n1`, …) that its edges use, each label
/// masked: two ids a mask writes the same stay two nodes. The CLI's DOT, a program's, keeps every id.
#[specforge_test(requirement = "FEATURE-050")]
fn a_model_s_dot_export_numbers_its_nodes_and_masks_their_labels() {
    let project = project();
    let replies = Cli::on(&project).mcp_session(&[
        initialize(1),
        tool(2, "specforge.export", json!({"format": "dot"})),
    ]);
    let dot = reply(&replies, 2)["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        !dot.contains(KEY) && !dot.contains(TOKEN_ID) && !dot.contains(OTHER_ID),
        "{dot}"
    );
    let nodes: Vec<&str> = dot
        .lines()
        .filter(|l| l.contains("[label=") && !l.contains("->"))
        .collect();
    // bar, baz and the two types.
    assert_eq!(nodes.len(), 4, "{dot}");
    for (at, line) in nodes.iter().enumerate() {
        assert!(
            line.trim_start().starts_with(&format!("\"n{at}\"")),
            "{dot}"
        );
    }
    assert!(
        dot.contains("[label=\"‹masked›\\nTok\"]") && dot.contains("[label=\"‹masked›\\nOther\"]"),
        "{dot}"
    );
    assert!(dot.contains("\" -> \"n"), "{dot}");
    let cli = Cli::on(&project)
        .run(&["export", "--format", "dot"])
        .exits(0);
    assert!(
        cli.stdout.contains(&format!("\"{TOKEN_ID}\" [label="))
            && cli.stdout.contains(&format!("\"{OTHER_ID}\" [label=")),
        "{}",
        cli.stdout
    );
}
