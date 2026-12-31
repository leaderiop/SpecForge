//! What the editor acts on is data (D-26(1)): a published diagnostic's URI, a definition's and a reference's location,
//! a rename's `WorkspaceEdit` (its keys and each `newText`) and the watchers' globs name the project's files exactly,
//! even under a folder named like a key (`ASIAPACIFICSALES2024` is an AWS key id's shape), and a rename writes the name
//! the user typed, a key's shape included. What the editor shows a person (a hover) still masks a key. Driven through
//! the transport, which writes every frame through the data door.

use serde_json::{Value, json};
use std::path::Path;

use crate::session::{Session, registered_globs, uri_of};

/// A folder named like an AWS key id: `ASIA` and 16 upper-case letters and digits.
const FOLDER: &str = "ASIAPACIFICSALES2024";
/// A name the user types for a rename, shaped like a bare `sk-` key.
const TYPED: &str = "sk-pUcvUHI2TNjrIO_NemOX6G";
/// A key a title quotes, which a hover shows a person.
const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";

const AUTH: &str = "behavior user_login \"Login\" {\n  types [auth_token, missing_token]\n}\n";

/// A project rooted at `<dir>/ASIAPACIFICSALES2024`, its `.spec` files under `spec/ASIAPACIFICSALES2024/`.
fn project(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let root = dir.join(FOLDER);
    let folder = root.join("spec").join(FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(root.join("specforge.json"), "{}").unwrap();
    std::fs::write(folder.join("auth.spec"), AUTH).unwrap();
    std::fs::write(
        folder.join("types.spec"),
        format!("type auth_token \"Token {KEY}\" {{\n}}\n"),
    )
    .unwrap();
    (root, folder)
}

/// Every string `value` holds, at any depth, object keys included.
fn strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        Value::Object(members) => {
            for (key, item) in members {
                out.push(key.clone());
                strings(item, out);
            }
        }
        _ => {}
    }
}

/// Every URI `value` names (a `uri` member or a `changes` key): each names the folder, none a mask.
fn exact_uris(what: &str, value: &Value) -> Vec<String> {
    let mut all = Vec::new();
    strings(value, &mut all);
    let uris: Vec<String> = all
        .into_iter()
        .filter(|text| text.starts_with("file://"))
        .collect();
    assert!(!uris.is_empty(), "{what}: no URI in {value}");
    for uri in &uris {
        assert!(
            uri.contains(&format!("/{FOLDER}/spec/{FOLDER}/")) && !uri.contains("‹masked›"),
            "{what}: {uri}"
        );
    }
    uris
}

#[tokio::test]
async fn the_editor_acts_on_exact_uris_edits_and_globs_and_a_hover_masks_a_key() {
    let dir = tempfile::TempDir::new().unwrap();
    let (root, folder) = project(dir.path());
    let capabilities =
        json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": true}}});
    let (mut session, _) = Session::start_with_capabilities(Some(&root), capabilities).await;

    // The watchers: each absolute glob names the root's folder as written.
    // The project's watchers (the static set before it is opened is relative).
    let registration = session
        .notification("client/registerCapability", |params| {
            registered_globs(&json!({ "params": params }))
                .iter()
                .any(|glob| glob.starts_with('/'))
        })
        .await
        .expect("the editor was asked to watch the project");
    let globs = registered_globs(&json!({ "params": registration }));
    let absolute: Vec<&String> = globs.iter().filter(|glob| glob.starts_with('/')).collect();
    assert!(!absolute.is_empty(), "{globs:?}");
    for glob in absolute {
        assert!(
            glob.contains(&format!("/{FOLDER}/")) && !glob.contains("‹masked›"),
            "{glob}"
        );
    }

    let auth = uri_of(&folder.join("auth.spec"));
    session.open(&auth, AUTH).await;
    let published = session
        .notification("textDocument/publishDiagnostics", |p| {
            p["diagnostics"]
                .as_array()
                .is_some_and(|d| d.iter().any(|d| d["code"] == "E003"))
        })
        .await
        .expect("E003 is published for the file the editor opened");
    exact_uris("publishDiagnostics", &json!({ "uri": published["uri"] }));

    // `auth_token` on line 1.
    let definition = session.goto_definition(&auth, 1, 10).await;
    let uris = exact_uris("definition", &definition["result"]);
    assert!(
        uris.iter().all(|uri| uri.ends_with("/types.spec")),
        "{uris:?}"
    );
    let references = session.references(&auth, 1, 10).await;
    assert_eq!(exact_uris("references", &references["result"]).len(), 2);

    let renamed = session.rename(&auth, 1, 10, "session_token").await;
    assert_eq!(exact_uris("rename", &renamed["result"]["changes"]).len(), 2);
    let renamed = session.rename(&auth, 1, 10, TYPED).await;
    exact_uris("rename to a key's shape", &renamed["result"]["changes"]);
    let mut texts = Vec::new();
    for edits in renamed["result"]["changes"].as_object().unwrap().values() {
        for edit in edits.as_array().unwrap() {
            texts.push(edit["newText"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(texts, [TYPED, TYPED], "{renamed}");

    // What the editor shows a person: the hover masks the key the title quotes.
    let hover = session.hover(&auth, 1, 10).await;
    let mut shown = Vec::new();
    strings(&hover["result"], &mut shown);
    let shown = shown.join("\n");
    // The mask, as the hover's markdown writes it (no character of it is markdown's).
    assert!(
        shown.contains("Token ‹masked›") && !shown.contains(KEY),
        "{shown}"
    );
}

/// A type id shaped like a GitHub token, which a reference names.
const TOKEN_ID: &str = "ghp_IDENT4vUCsMehGAkWvj7FAc9QeWJKY40uvSw";

/// The tree's and the graph's views (D-27(4)): each node and edge carries its data exact (what the client navigates
/// and matches by) and, beside it, its `display` members, masked by the display door before any cut (what the client
/// shows): an id, a title and each field's name and value; an edge's source, target and label.
#[tokio::test]
async fn the_views_carry_display_members_masked_beside_their_exact_data() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().join("p");
    std::fs::create_dir_all(root.join("spec")).unwrap();
    std::fs::write(root.join("specforge.json"), "{}").unwrap();
    let text = format!(
        "behavior bar \"Bar {KEY}\" {{\n  contract \"use {KEY}\"\n  types [{TOKEN_ID}]\n}}\n\ntype {TOKEN_ID} \"Tok\" {{\n}}\n"
    );
    std::fs::write(root.join("spec/a.spec"), &text).unwrap();
    let (mut session, _) = Session::start(Some(&root)).await;

    let graph = session.request("specforge/graph", Value::Null).await;
    let nodes = graph["result"]["graph"]["nodes"].as_array().unwrap();
    let node = |id: &str| nodes.iter().find(|n| n["id"] == id).unwrap().clone();
    let bar = node("bar");
    assert_eq!(bar["title"], format!("Bar {KEY}"), "{bar}");
    assert_eq!(bar["fields"]["contract"], format!("use {KEY}"), "{bar}");
    assert_eq!(
        bar["display"],
        json!({"id": "bar", "kind": "behavior", "title": "Bar ‹masked›",
               "fields": [["contract", "use ‹masked›"], ["types", "‹masked›"]]}),
        "{bar}"
    );
    let token = node(TOKEN_ID);
    assert_eq!(token["display"]["id"], "‹masked›", "{token}");
    let edges = graph["result"]["graph"]["edges"].as_array().unwrap();
    let edge = edges.iter().find(|e| e["source"] == "bar").unwrap();
    assert_eq!(edge["target"], TOKEN_ID, "{edge}");
    assert_eq!(
        edge["display"],
        json!({"source": "bar", "target": "‹masked›", "label": "types"}),
        "{edge}"
    );

    // The entity under the cursor (`bar`, line 0) carries the same members.
    let uri = uri_of(&root.join("spec/a.spec"));
    session.open(&uri, &text).await;
    let entity = session
        .request(
            "specforge/entity",
            json!({"textDocument": {"uri": uri}, "position": {"line": 0, "character": 10}}),
        )
        .await;
    assert_eq!(entity["result"]["display"], bar["display"], "{entity}");
    assert_eq!(entity["result"]["title"], format!("Bar {KEY}"), "{entity}");
}
