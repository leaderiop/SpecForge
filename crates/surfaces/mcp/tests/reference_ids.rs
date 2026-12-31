//! A reference field's value is an entity id the graph holds (D-32(3)): a model reads it exact wherever a field is
//! written, in `specforge.query`, `specforge.export` (graph and context), `specforge.inspect` and the context prompt,
//! as it reads the node's own `id`; a field's prose beside it is masked, and so is any text a reference field holds
//! that names nothing of the project (D-33(4)).

use crate::support::*;
use serde_json::{Value, json};
use specforge_extension_sdk::DeclaredCategory;
use specforge_extension_sdk::prelude::*;
use specforge_wasm::testing::InProcessRuntime;
use std::sync::Arc;

/// A requirement id shaped like an AWS key id: data, exact to a model.
const ID: &str = "AKIASTORE00000000001";
/// A GitHub token a field's prose quotes.
const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
const REFS: &str = "@pin/refs";

/// `@pin/refs`: a `requirement`, and a `phase` naming it in a reference list, a reference and a block list's
/// reference member, beside prose.
fn refs() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(REFS, "0.1.0"));
    c.raw_category(
        DeclaredCategory::Entities,
        json!([
            {"name": "requirement", "keyword": "requirement"},
            {"name": "phase", "keyword": "phase", "fields": [
                {"name": "requirements", "field_type": "reference_list", "target_kind": "requirement"},
                {"name": "lead", "field_type": "reference", "target_kind": "requirement"},
                {"name": "gaps", "field_type": "block_list", "members": [
                    {"name": "requirement", "field_type": "reference", "target_kind": "requirement"},
                    {"name": "why", "field_type": "string"},
                ]},
                {"name": "note", "field_type": "string"},
            ]},
        ]),
    );
    c
}

fn served() -> Served {
    let runtime = InProcessRuntime::new().with(refs);
    TestProject::new()
        .enabling(&[REFS])
        .file(
            "a.spec",
            format!(
                "requirement {ID} \"R\" {{\n}}\nphase p1 \"P\" {{\n  requirements [{ID}]\n  lead {ID}\n  \
                 gaps [ {{ requirement {ID}  why \"see {KEY}\" }} ]\n  note \"see {KEY}\"\n}}\n"
            ),
        )
        .serve_in(Arc::new(runtime))
}

/// `fields` holds the id exact in each reference, and the prose masked.
fn exact_ids(what: &str, fields: &Value) {
    assert_eq!(
        *fields,
        json!({
            "requirements": [ID],
            "lead": ID,
            "gaps": [{"requirement": ID, "why": "see ‹masked›"}],
            "note": "see ‹masked›",
        }),
        "{what}"
    );
}

/// The phase in an export's `nodes`.
fn phase(export: &Value) -> &Value {
    export["nodes"]
        .as_array()
        .and_then(|nodes| nodes.iter().find(|n| n["id"] == "p1"))
        .unwrap_or_else(|| panic!("{export}"))
}

#[specforge_test_macros::test(requirement = "FEATURE-064")]
fn a_reference_is_read_exact_wherever_a_field_is_written() {
    let mut served = served();
    let queried = served.tool("specforge.query", json!({"entity_id": "p1", "depth": 0}));
    exact_ids("query", &queried["nodes"][0]["fields"]);
    let exported = served.tool("specforge.export", json!({}));
    exact_ids("export", &phase(&exported)["fields"]);
    let context = served.tool("specforge.export", json!({"format": "context"}));
    exact_ids("export context", &phase(&context)["fields"]);
    let inspected = served.tool("specforge.inspect", json!({"entity_id": "p1"}));
    exact_ids("inspect", &inspected["fields"]);
    let prompt = get_prompt(
        &mut served,
        "specforge://prompts/context",
        json!({"entity_id": "p1", "structural_constraints": ["p1"]}),
    );
    let payload: Value = serde_json::from_str(&prompt_text(&prompt)).unwrap();
    exact_ids("context prompt", &payload["fields"]);
    exact_ids(
        "context prompt constraint",
        &payload["structural_constraint_entities"][0]["fields"],
    );
    for text in [&queried, &exported, &context, &inspected, &prompt] {
        assert!(!text.to_string().contains(KEY), "{text}");
    }
}

/// A text in a reference field that names nothing the project holds is prose, wherever it is written and whatever its
/// form (a sentence, a URL, a well-formed id): masked in every document a field is written in, and as the unresolved
/// reference's `data.target`. A name an entity bears (`AKIA…` from another scope of an export) stays exact.
#[specforge_test_macros::test(requirement = "FEATURE-064")]
fn a_reference_that_names_nothing_is_prose() {
    let runtime = InProcessRuntime::new().with(refs);
    let mut served = TestProject::new()
        .enabling(&[REFS])
        .file(
            "a.spec",
            format!(
                "requirement {ID} \"R\" {{\n}}\nphase p1 \"P\" {{\n  requirements [\"see {KEY}\", {ID}, {KEY}]\n  \
                 lead \"https://bot:{KEY}@git.test/x\"\n  gaps [ {{ requirement \"see {KEY}\"  why \"w\" }} ]\n}}\n"
            ),
        )
        .serve_in(Arc::new(runtime));
    let expected = json!({
        "requirements": ["see ‹masked›", ID, "‹masked›"],
        "lead": "https://‹masked›@git.test/x",
        "gaps": [{"requirement": "see ‹masked›", "why": "w"}],
    });
    let validated = served.tool("specforge.validate", json!({}));
    let targets: Vec<&Value> = validated
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == "E003")
        .map(|d| &d["data"]["target"])
        .collect();
    assert_eq!(targets.len(), 4, "{validated}");
    let inspected = served.tool("specforge.inspect", json!({"entity_id": "p1"}));
    assert_eq!(inspected["fields"], expected, "{inspected}");
    let queried = served.tool("specforge.query", json!({"entity_id": "p1", "depth": 0}));
    assert_eq!(queried["nodes"][0]["fields"], expected, "{queried}");
    let exported = served.tool("specforge.export", json!({}));
    assert_eq!(phase(&exported)["fields"], expected, "{exported}");
    let context = served.tool("specforge.export", json!({"format": "context"}));
    assert_eq!(phase(&context)["fields"], expected, "{context}");
    for text in [&validated, &inspected, &queried, &exported, &context] {
        assert!(!text.to_string().contains(KEY), "{text}");
    }
    // What a refusal is about: the request's own text until the project holds it.
    let refused = tool_json(&served.call_tool("specforge.inspect", json!({"entity_id": KEY})));
    assert_eq!(refused["entity_id"], "‹masked›", "{refused}");
    assert!(!refused.to_string().contains(KEY), "{refused}");
}
