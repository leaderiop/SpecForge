//! The requests only SpecForge's editor client asks (ADR 0268): the session's graph, the entity
//! under the cursor, and the notification that follows a rebuild.

use crate::recorder::graph_changed;
use crate::served::Served;
use crate::session::Session;
use serde_json::{Value, json};
use specforge_lsp::ClientSupport;
use specforge_test_macros::test as spec;

/// `@gsd/core` and its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];

/// Milestone `v1.0`, requirement `AUTH-01` (line 2) and phase `01` of `v1.0` (line 7), which lists `AUTH-01` on line 11.
const TEXT: &str = "milestone v1.0 \"M\" {\n}\nrequirement AUTH-01 \"Log in\" {\n  text \"returns an auth token\"\n  category \"Auth\"\n  tier v1\n}\nphase 01 \"Login\" {\n  milestone v1.0\n  slug \"login\"\n  goal \"g\"\n  requirements [AUTH-01]\n  success_criteria [\"a\", \"b\"]\n}\n";

/// Phases of `v1.0`: `01` depends only on itself, `02` on nothing, `03` on `04`.
const SELF: &str = "milestone v1.0 \"M\" {\n}\nphase 01 \"Loner\" {\n  milestone v1.0\n  depends_on [01]\n}\nphase 02 \"Orphan\" {\n  milestone v1.0\n}\nphase 03 \"Left\" {\n  milestone v1.0\n  depends_on [04]\n}\nphase 04 \"Right\" {\n  milestone v1.0\n}\n";

/// The ids of a `specforge/graph` answer's nodes.
fn node_ids(reply: &Value) -> Vec<&str> {
    reply["result"]["graph"]["nodes"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect()
}

#[spec(requirement = "FEATURE-078")]
#[tokio::test]
async fn the_graph_request_answers_the_session_graph() {
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "a.spec", TEXT).await;
    // Typed in the editor, never written to disk.
    let typed = format!("{TEXT}milestone v2.0 \"Unsaved\" {{\n}}\n");
    client
        .did_change(&uri, 2, vec![json!({"text": typed})])
        .await;
    client
        .wait_for_notification("textDocument/publishDiagnostics", 5000)
        .await;

    let reply = client.request("specforge/graph", Value::Null).await;
    let ids = node_ids(&reply);
    for id in ["AUTH-01", "v1.0/01", "v1.0", "v2.0"] {
        assert!(ids.contains(&id), "{id} in {ids:?}");
    }
    let edges = reply["result"]["graph"]["edges"].as_array().unwrap();
    assert!(
        edges.iter().any(|e| e["source"] == "v1.0/01"
            && e["target"] == "AUTH-01"
            && e["label"] == "requirements"),
        "{reply}"
    );
    // No `@gsd/core` kind declares an icon (see `the_graph_request_sends_each_kinds_declared_icon`).
    assert_eq!(
        reply["result"]["kinds"],
        json!({"milestone": 19, "phase": 19, "requirement": 19}),
        "{reply}"
    );
}

/// Each icon a kind may declare, and the symbol kind the editor is sent for it.
const ICONS: [(&str, u32); 12] = [
    ("Method", 6),
    ("Struct", 23),
    ("Class", 5),
    ("Module", 2),
    ("Constant", 14),
    ("Event", 24),
    ("Interface", 11),
    ("Property", 7),
    ("Variable", 13),
    ("Text", 15),
    ("Package", 4),
    ("Folder", 3),
];

/// The `@gsd/core` kinds above declare no icon, so every one is `Object` (19). An in-process `@test/icons` declares a
/// kind per icon, plus one with an icon no symbol kind matches and one with none: those two are `Object` too.
#[spec(requirement = "FEATURE-078")]
fn the_graph_request_sends_each_kinds_declared_icon() {
    let kind = |icon: &str| format!("k_{}", icon.to_lowercase());
    let mut text = String::new();
    for name in ICONS
        .iter()
        .map(|(icon, _)| kind(icon))
        .chain(["k_sparkle".to_string(), "k_plain".to_string()])
    {
        text.push_str(&format!("{name} {name}_1 \"T\" {{}}\n"));
    }
    let served = Served::new(&[("a.spec", text.as_str())])
        .extension("@test/icons", move |c| {
            for (icon, _) in ICONS {
                c.kind(&kind(icon), |k| {
                    k.lsp_icon(icon);
                });
            }
            c.kind("k_sparkle", |k| {
                k.lsp_icon("Sparkle");
            });
            c.kind("k_plain", |_| {});
        })
        .open(&["a.spec"]);
    let reply = specforge_lsp::views::graph(&served.state()).unwrap();
    let mut expected: serde_json::Map<String, Value> = ICONS
        .iter()
        .map(|(icon, symbol)| (kind(icon), json!(symbol)))
        .collect();
    expected.insert("k_sparkle".into(), json!(19));
    expected.insert("k_plain".into(), json!(19));
    assert_eq!(reply["kinds"], Value::Object(expected), "{reply}");
}

#[spec(requirement = "FEATURE-078")]
#[tokio::test]
async fn the_graph_request_counts_no_self_edge() {
    let (mut client, _uri, _dir) = Session::with_extensions(GSD, "a.spec", SELF).await;
    let reply = client.request("specforge/graph", Value::Null).await;
    let edges = reply["result"]["graph"]["edges"].as_array().unwrap();
    assert!(
        edges.iter().any(|e| e["source"] == "v1.0/01"
            && e["target"] == "v1.0/01"
            && e["label"] == "depends_on"),
        "the export keeps the self-edge: {reply}"
    );
    assert_eq!(
        reply["result"]["degrees"],
        // Each phase's edge to its milestone counts; `01`'s edge to itself does not.
        json!({"v1.0": 4, "v1.0/01": 1, "v1.0/02": 1, "v1.0/03": 2, "v1.0/04": 2}),
        "{reply}"
    );
}

#[spec(requirement = "FEATURE-078")]
#[tokio::test]
async fn the_entity_request_names_what_the_cursor_names() {
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "a.spec", TEXT).await;
    let at = |line: u32, character: u32| json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}});

    // `token`, inside the requirement's text, names nothing.
    let reply = client.request("specforge/entity", at(3, 26)).await;
    assert_eq!(reply["result"], Value::Null, "{reply}");

    let reply = client.request("specforge/entity", at(11, 18)).await;
    let node = &reply["result"];
    assert_eq!(node["id"], "AUTH-01", "{reply}");
    assert_eq!(node["kind"], "requirement", "{reply}");
    assert_eq!(node["line"], 3, "{reply}");
    assert!(node["file"].is_string(), "{reply}");
    assert!(node["fields"]["text"].is_string(), "{reply}");

    let reply = client.request("specforge/entity", at(7, 6)).await;
    assert_eq!(reply["result"]["id"], "v1.0/01", "{reply}");
}

#[spec(requirement = "FEATURE-078")]
fn a_rebuild_notifies_only_a_client_that_declared_it() {
    let grown = "behavior login \"Login\" {\n  contract \"x\"\n}\nbehavior b \"B\" {\n  depends_on [login]\n}\n";
    for declared in [true, false] {
        let mut served = Served::detached().client(ClientSupport {
            graph_changed: declared,
            ..Default::default()
        });
        let uri = served.uri("graph.spec");
        served.open_document(&uri, "behavior login \"Login\" {\n  contract \"x\"\n}\n");
        served.edit("graph.spec", grown);
        assert_eq!(
            graph_changed(&served.sent()),
            declared,
            "declared {declared}"
        );
    }
}

#[spec(requirement = "FEATURE-078")]
#[tokio::test]
async fn a_rebuild_sends_the_notification_over_the_wire() {
    let (mut client, uri, _dir, _) = Session::with_extensions_as(
        GSD,
        "a.spec",
        TEXT,
        json!({"experimental": {"specforgeGraphChanged": true}}),
    )
    .await;
    let typed = format!("{TEXT}milestone v2.0 \"Unsaved\" {{\n}}\n");
    client
        .did_change(&uri, 2, vec![json!({"text": typed})])
        .await;
    let sent = client
        .notification_within(
            "specforge/graphChanged",
            std::time::Duration::from_secs(5),
            |_| true,
        )
        .await;
    assert!(sent.is_some(), "no specforge/graphChanged within 5 s");
}

/// A `.spec` file whose name holds U+202E and a C1 CSI: the graph answer names it, and the frame carries both as JSON
/// escapes (the transport's safe serializer; [`Session`] checks every frame it reads), parsing to the name itself.
#[spec(requirement = "FEATURE-078")]
#[tokio::test]
async fn the_graph_answer_carries_no_raw_control_or_bidirectional_character_whatever_a_file_name_holds()
 {
    let file = "a\u{202e}\u{9b}31m.spec";
    let (mut client, _uri, _dir) = Session::with_extensions(GSD, file, TEXT).await;
    let reply = client.request("specforge/graph", Value::Null).await;
    assert!(node_ids(&reply).contains(&"AUTH-01"), "{reply}");
    assert!(reply.to_string().contains(file), "{reply}");
}
