//! The LSP's code actions: what navigation's fixes are, applied to a document (the fixes themselves are tested in
//! specforge-ops). A verify stub is answered in process over a fake's testable kind; the rest go over the wire on
//! `@gsd/core` texts.

use crate::served::Served;
use specforge_test_macros::test as spec;
use tower_lsp::lsp_types::{Position, Range};

/// `@gsd/core` and its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];

#[spec(requirement = "FEATURE-008")]
#[spec(requirement = "FEATURE-024")]
fn missing_verify_produces_stub() {
    // `first` has no verify statement; `second` follows it in the file.
    let text = "behavior first \"First\" {\n  contract \"c\"\n}\n\n\
                behavior second \"Second\" {\n  contract \"c\"\n  verify unit \"s\"\n}\n";
    let served = Served::new(&[("flows.spec", text)])
        .extension("@test/kinds", |c| {
            c.kind("behavior", |k| {
                k.testable(true).supports_verify(true);
                k.field("contract", |f| {
                    f.field_type(specforge_extension_sdk::prelude::FieldType::String);
                });
            });
        })
        .open(&["flows.spec"]);
    let uri = served.uri("flows.spec").to_string();
    let range = Range::new(Position::new(0, 0), Position::new(8, 0));
    let actions =
        specforge_lsp::answers::code_actions(&served.state(), &served.uri("flows.spec"), range);
    let resp = serde_json::to_value(actions).unwrap();
    let actions = resp.as_array().cloned().unwrap_or_default();
    let stub = actions
        .iter()
        .find(|a| a["title"] == "Add verify stub for first")
        .unwrap_or_else(|| panic!("no verify stub action in {resp}"));
    // The edit targets the .spec file itself, and nothing else.
    let changes = stub["edit"]["changes"].as_object().unwrap();
    assert_eq!(changes.keys().collect::<Vec<_>>(), [&uri]);
    let edits = changes[&uri].as_array().unwrap();
    assert_eq!(edits.len(), 1);

    // Applied, the stub lands inside `first`'s block, before its brace.
    let edited = insert(text, &edits[0]);
    assert_eq!(
        edited,
        "behavior first \"First\" {\n  contract \"c\"\n  verify unit \"first — TODO\"\n}\n\n\
         behavior second \"Second\" {\n  contract \"c\"\n  verify unit \"s\"\n}\n"
    );
    let parsed = specforge_parser::parse(&edited, "flows.spec");
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let first = parsed
        .entities
        .iter()
        .find(|e| e.id.raw == "first")
        .unwrap();
    assert_eq!(first.obligations.len(), 1, "{:?}", first.obligations);
}

/// `text` with the zero-width insertion `edit` applied.
fn insert(text: &str, edit: &serde_json::Value) -> String {
    let (start, end) = (&edit["range"]["start"], &edit["range"]["end"]);
    assert_eq!(start, end, "an insertion, not a replacement: {edit}");
    let line = start["line"].as_u64().unwrap() as usize;
    let character = start["character"].as_u64().unwrap() as usize;
    let offset: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    let offset = offset + character;
    format!(
        "{}{}{}",
        &text[..offset],
        edit["newText"].as_str().unwrap(),
        &text[offset..]
    )
}

/// Phase `01` names milestone `v1.0` (line 1) and phase `02` milestone `v2.0` (line 8), neither of which exists.
const TWO_DANGLING: &str = "phase 01 \"A\" {\n  milestone        v1.0\n  slug             \"a\"\n  goal             \"g\"\n  success_criteria [\"a\", \"b\"]\n}\n\n\
                            phase 02 \"B\" {\n  milestone        v2.0\n  slug             \"b\"\n  goal             \"g\"\n  success_criteria [\"a\", \"b\"]\n}\n";

/// The actions offered at a range are those whose diagnostic overlaps it: each reference's line offers its own stub,
/// the line between the blocks none.
#[tokio::test]
async fn actions_are_those_overlapping_the_requested_range() {
    let (mut client, uri, _dir) =
        crate::session::Session::with_extensions(GSD, "phases.spec", TWO_DANGLING).await;
    let titles = |resp: &serde_json::Value| -> Vec<String> {
        let mut titles: Vec<String> = resp["result"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|a| a["title"].as_str().unwrap().to_string())
            .collect();
        titles.sort();
        titles
    };
    let on_first = client.code_action(&uri, 1, 0, 1, 23).await;
    assert_eq!(
        titles(&on_first),
        ["Create milestone stub for v1.0"],
        "{on_first}"
    );
    let on_second = client.code_action(&uri, 8, 0, 8, 23).await;
    assert_eq!(
        titles(&on_second),
        ["Create milestone stub for v2.0"],
        "{on_second}"
    );
    let between = client.code_action(&uri, 6, 0, 6, 0).await;
    assert!(between["result"].is_null(), "{between}");
}

#[spec(requirement = "FEATURE-059")]
#[tokio::test]
async fn lsp_fixes_are_versioned() {
    let text = "phase 01 \"A\" {\n  milestone        v1.0\n  slug             \"a\"\n  goal             \"g\"\n  success_criteria [\"a\", \"b\"]\n}\n";
    let (mut client, uri, _dir, _) = crate::session::Session::with_extensions_as(
        GSD,
        "phases.spec",
        text,
        serde_json::json!({"workspace": {"workspaceEdit": {"documentChanges": true}}}),
    )
    .await;
    let resp = client.code_action(&uri, 0, 0, 6, 0).await;
    let actions = resp["result"].as_array().cloned().unwrap_or_default();
    let stub = actions
        .iter()
        .find(|a| a["title"] == "Create milestone stub for v1.0")
        .unwrap_or_else(|| panic!("no milestone stub action in {resp}"));
    let versioned = &stub["edit"]["documentChanges"][0]["textDocument"];
    assert!(versioned["version"].is_number(), "{stub}");
    assert!(stub["edit"]["changes"].is_null(), "{stub}");
}
