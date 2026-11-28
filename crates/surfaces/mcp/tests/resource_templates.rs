//! What a core resource template makes of its placeholder: one non-empty,
//! percent-decoded path segment, or a reserved placeholder's non-empty path,
//! or a refusal naming the placeholder (ADR 0103 D2-D3, ADR 0355 D4).

use serde_json::{Value, json};
use specforge_mcp::McpServer;
use specforge_test::prelude::*;

use crate::support::*;

/// `@gsd/core` with its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];

const SOURCE: &str = "requirement alpha \"Alpha\" {\n  text     \"The system MUST work.\"\n  category \"c\"\n  tier     v2\n}\n";

fn served() -> Served {
    TestProject::new()
        .enabling(GSD)
        .file("main.spec", SOURCE)
        .serve_components()
}

/// A resource read's JSON-RPC error.
fn read_error(server: &mut McpServer, uri: &str) -> Value {
    let reply = read_resource(server, uri);
    assert!(reply["result"].is_null(), "{uri} is served: {reply}");
    reply["error"].clone()
}

/// `uri` is refused as invalid input naming `argument`.
fn assert_refused(server: &mut McpServer, uri: &str, argument: &str) {
    let error = read_error(server, uri);
    assert_eq!(error["code"], json!(-32602), "{uri}: {error}");
    assert_eq!(error["data"]["code"], "invalid_input", "{uri}: {error}");
    assert_eq!(error["data"]["argument"], argument, "{uri}: {error}");
    assert_eq!(error["data"]["uri"], uri, "{uri}: {error}");
}

#[specforge_test(requirement = "FEATURE-073")]
fn an_entity_placeholder_is_a_non_empty_path() {
    let mut server = served();
    // Positive control: both entity templates expand for the project's requirement.
    for uri in ["specforge://graph/alpha", "specforge://context/alpha"] {
        let reply = read_resource(&mut server, uri);
        assert!(reply["error"].is_null(), "{uri}: {reply}");
        assert!(
            reply["result"]
                .to_string()
                .contains("The system MUST work."),
            "{uri}: {reply}"
        );
    }
    for uri in [
        "specforge://graph/",
        "specforge://context/",
        "specforge://graph/alpha//x",
        "specforge://context/alpha/",
    ] {
        assert_refused(&mut server, uri, "entity_id");
    }
    // A dot segment, written or encoded, and an encoded empty segment are no entity id.
    for uri in [
        "specforge://graph/a/../b",
        "specforge://graph/%2E%2E",
        "specforge://graph/a%2F%2Fb",
    ] {
        assert_refused(&mut server, uri, "entity_id");
    }
    // A path the graph lacks is not found, no longer malformed.
    let error = read_error(&mut server, "specforge://graph/alpha/x");
    assert_eq!(error["data"]["code"], "entity_not_found", "{error}");
}

#[specforge_test(requirement = "FEATURE-064")]
fn a_kind_placeholder_is_one_non_empty_segment() {
    let mut server = served();
    // Positive control: the kind template expands for the requirement kind.
    let reply = read_resource(&mut server, "specforge://entities/requirement");
    assert!(reply["error"].is_null(), "{reply}");
    assert!(reply["result"].to_string().contains("alpha"), "{reply}");
    for uri in [
        "specforge://entities/",
        "specforge://entities/requirement/extra",
    ] {
        assert_refused(&mut server, uri, "kind");
    }
}

/// A server whose project holds two ref entities with characters the old charset refused.
fn served_with_refs() -> Served {
    TestProject::new()
        .enabling(GSD)
        .file("main.spec", SOURCE)
        .file(
            "refs.spec",
            "ref doc.page:v1+2 \"A page\"\nref gh.pr:org/repo#12 \"A pull request\"\n",
        )
        .serve_components()
}

#[specforge_test(requirement = "FEATURE-073")]
fn a_scheme_ref_id_is_an_entity_id_in_both_entity_templates() {
    let mut server = served_with_refs();
    for (uri, id) in [
        ("specforge://graph/doc.page:v1+2", "doc.page:v1+2"),
        (
            "specforge://graph/gh.pr:org%2Frepo%2312",
            "gh.pr:org/repo#12",
        ),
        ("specforge://context/doc.page:v1+2", "doc.page:v1+2"),
    ] {
        let reply = read_resource(&mut server, uri);
        assert!(reply["error"].is_null(), "{uri}: {reply}");
        assert!(reply["result"].to_string().contains(id), "{uri}: {reply}");
    }
    for uri in [
        "specforge://graph/a..b",
        "specforge://graph/a.b-c:d",
        "specforge://context/-1abc",
    ] {
        assert_refused(&mut server, uri, "entity_id");
    }
}
