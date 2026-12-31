//! The context export and the context prompt carry the same members of every entity (ADR 0236).

use serde_json::{Value, json};
use specforge_test_macros::test as specforge_test;
use std::collections::BTreeSet;

use crate::support::TestProject;
use crate::support::pairing::{mcp_calls, served};

/// Every entity of `project`: its context resource (depth 0) against its context prompt. Returns the names of the
/// members compared, over all entities.
fn assert_one_agent_context(project: TestProject) -> BTreeSet<String> {
    let mut served = served(project);
    let listed = mcp_calls(
        &mut served,
        &[json!({"name": "specforge.list", "arguments": {}})],
    )
    .pop()
    .unwrap();
    let ids: Vec<String> = listed["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] != "spec") // a spec's id (`todo-app`) is no entity ID
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect();
    assert!(ids.len() > 1, "{listed}");
    let mut compared = BTreeSet::new();
    for id in &ids {
        let calls = [
            json!({"method": "resources/read", "params": {"uri": format!("specforge://context/{id}?depth=0")}}),
            json!({"method": "prompts/get", "params": {"name": "specforge://prompts/context", "arguments": {"entity_id": id}}}),
        ];
        let [export, prompt]: [Value; 2] = mcp_calls(&mut served, &calls).try_into().unwrap();
        let node = &export["nodes"][0];
        assert!(!node.is_null(), "{export}");
        let payload: Value =
            serde_json::from_str(prompt["messages"][1]["content"]["text"].as_str().unwrap())
                .unwrap();
        // Every member the prompt carries is in the node once: lifted (a string) or under `fields`.
        let fields = payload["fields"].as_object().unwrap();
        compared.extend(fields.keys().cloned());
        for (name, value) in fields {
            match node["fields"].get(name) {
                Some(kept) => assert_eq!(kept, value, "{id}.{name}: {node}"),
                None => assert!(
                    node[name].is_string(),
                    "{id}: `{name}` neither kept nor lifted: {node}"
                ),
            }
        }
        for name in node["fields"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k)
        {
            assert!(
                fields.contains_key(name),
                "{id}: `{name}` only in the export"
            );
        }
        assert_eq!(node.get("annotations"), payload.get("annotations"), "{id}");
        assert_eq!(node.get("methods"), payload.get("methods"), "{id}");
        assert_eq!(
            node.get("verify").cloned().unwrap_or_else(|| json!([])),
            payload["verify_expectations"],
            "{id}"
        );
    }
    compared
}

#[specforge_test(requirement = "FEATURE-001")]
fn the_context_export_and_prompt_carry_the_same_members() {
    let compared = assert_one_agent_context(TestProject::copy_of(
        specforge_repo_root::repo_root().join("examples/todo-app"),
    ));
    assert!(compared.contains("text"), "{compared:?}");
    let project = TestProject::new().enabling(&["@specforge/checks", "@gsd/core"]);
    project.write(
        "app.spec",
        concat!(
            "requirement SAVE-01 \"Save\" {\n  text \"The system MUST save\"\n  category \"Store\"\n  tier v1\n}\n\n",
            "milestone v1.0 \"One\" {\n  goal \"Records are kept\"\n}\n\n",
            "phase 01 \"Store\" {\n  milestone v1.0\n  slug \"store\"\n  goal \"The store saves\"\n",
            "  requirements [SAVE-01]\n  success_criteria [\"the store is open\", \"the record is on disk\"]\n}\n",
        ),
    );
    // The phase's list and the requirement's text are authored members, beside the computed ones every gsd entity has.
    let compared = assert_one_agent_context(project);
    for member in ["success_criteria", "text"] {
        assert!(
            compared.contains(member),
            "{member} not compared: {compared:?}"
        );
    }
}
