use super::compiled_support::{
    built_on_gsd, check_document, checked, exported, exported_as, query_document, schema_of, specs,
    stats_of,
};
use specforge_ops::analysis::check::CheckOptions;
use specforge_ops::read::export::Format;
use specforge_ops::read::schema::SchemaRequest;
use specforge_test_macros::test as specforge_test;
use std::collections::BTreeSet;

// --- Every kind of the roadmap text through check/export/query/stats ---

/// The kinds `specs::ROADMAP` holds, each typed by `@gsd/core`.
const ROADMAP_KINDS: [&str; 4] = ["decision", "milestone", "phase", "requirement"];

fn kind_set(kinds: impl IntoIterator<Item = impl Into<String>>) -> BTreeSet<String> {
    kinds.into_iter().map(Into::into).collect()
}

#[test]
fn check_accepts_every_kind_of_the_roadmap() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    assert!(checked(&compiled, CheckOptions::default()).ok());
    let levels: Vec<String> = check_document(&compiled, CheckOptions::default())
        .iter()
        .filter(|d| d["severity"] != "Info")
        .map(|d| d.to_string())
        .collect();
    assert!(levels.is_empty(), "{levels:?}");
    // The kinds are typed: the project's schema registers each of them.
    let registered: BTreeSet<String> =
        schema_of(&compiled, &SchemaRequest::default())["entity_kinds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k["name"].as_str().unwrap().to_string())
            .collect();
    let roadmap = kind_set(ROADMAP_KINDS);
    assert!(roadmap.is_subset(&registered), "{registered:?}");
}

#[test]
fn a_roadmap_phase_without_its_goal_is_e006_on_that_phase() {
    // Typed, a phase requires its `goal` (positive control: untyped, nothing would be required).
    let without_goal =
        specs::ROADMAP.replace("    goal             \"The parsed input is emitted\"\n", "");
    assert_ne!(without_goal, specs::ROADMAP);
    let (_project, compiled) = built_on_gsd(&[("main.spec", &without_goal)]);

    let e006: Vec<String> = check_document(&compiled, CheckOptions::default())
        .iter()
        .filter(|d| d["code"] == "E006")
        .map(|d| d["message"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(e006.len(), 1, "{e006:?}");
    assert!(
        e006[0].contains("'goal'") && e006[0].contains("v1/02"),
        "{e006:?}"
    );
}

#[specforge_test(requirement = "FEATURE-057")]
fn export_graph_includes_all_entity_kinds() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    let parsed = exported(&compiled);
    let nodes = parsed["nodes"].as_array().unwrap();
    let kinds = kind_set(nodes.iter().map(|n| n["kind"].as_str().unwrap()));
    assert_eq!(kinds, kind_set(ROADMAP_KINDS));
}

#[specforge_test(requirement = "FEATURE-001")]
fn export_brief_includes_all_entity_kinds() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    let parsed =
        serde_json::from_str::<serde_json::Value>(&exported_as(&compiled, Format::Brief)).unwrap();
    let nodes = parsed["nodes"].as_array().unwrap();

    let kinds = kind_set(nodes.iter().map(|n| n["kind"].as_str().unwrap()));
    assert_eq!(kinds, kind_set(ROADMAP_KINDS));

    // Only IDs, kinds and titles: no contract, fields or source location.
    for node in nodes {
        let keys: std::collections::BTreeSet<&str> = node
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert!(
            keys.is_subset(&["id", "kind", "title"].into_iter().collect()),
            "brief node carries more than id/kind/title: {node}"
        );
        assert!(keys.contains("id") && keys.contains("kind"), "{node}");
    }
    let parse = nodes.iter().find(|n| n["id"] == "PARSE-01").unwrap();
    assert_eq!(parse["kind"], "requirement");
    assert!(parse["title"].is_string());

    // And the edges, as the full graph export has them.
    let graph = exported(&compiled);
    assert!(!parsed["edges"].as_array().unwrap().is_empty());
    let edge_set = |v: &serde_json::Value| {
        v["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["source"].as_str().unwrap().to_string(),
                    e["target"].as_str().unwrap().to_string(),
                    e["label"].as_str().unwrap().to_string(),
                )
            })
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(edge_set(&parsed), edge_set(&graph));
}

#[specforge_test(requirement = "FEATURE-001")]
fn export_context_shows_the_fields_and_computed_values_of_each_kind() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    let parsed =
        serde_json::from_str::<serde_json::Value>(&exported_as(&compiled, Format::Context))
            .unwrap();
    let nodes = parsed["nodes"].as_array().unwrap();
    let node = |id: &str| nodes.iter().find(|n| n["id"] == id).unwrap();

    // A requirement shows its written text and the status `@gsd/core` computes for it.
    let parse = node("PARSE-01");
    assert_eq!(
        parse["fields"]["text"],
        "The system parses every valid input"
    );
    assert_eq!(parse["fields"]["status"], "pending");
    assert!(
        parse["computed"]
            .as_array()
            .is_some_and(|c| c.contains(&"status".into())),
        "{parse}"
    );
    // A phase shows its goal; its status is computed too.
    let phase = node("v1/01");
    assert_eq!(phase["fields"]["goal"], "Every valid input parses");
    assert_eq!(phase["fields"]["status"], "not_started");
}

#[test]
fn query_by_kind_filter_keeps_the_requirements() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    let ids = |kinds: &[&str]| -> Vec<String> {
        let parsed = query_document(&compiled, "01", Some(1), kinds);
        let mut ids: Vec<String> = parsed["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(ids(&["requirement"]), ["PARSE-01", "READ-01", "v1/01"]);
    assert_eq!(ids(&[]).len(), 6, "{:?}", ids(&[]));
}

#[test]
fn query_by_kind_filter_keeps_the_decision() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    let parsed = query_document(&compiled, "01", Some(1), &["decision"]);
    let nodes = parsed["nodes"].as_array().unwrap();
    let kinds: Vec<(&str, &str)> = nodes
        .iter()
        .map(|n| (n["id"].as_str().unwrap(), n["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        kinds,
        [("v1/01", "phase"), ("v1/01/parse_first", "decision")]
    );
}

#[specforge_test(requirement = "FEATURE-025")]
fn stats_entities_by_kind_counts_all_kinds() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    let parsed = serde_json::to_value(stats_of(&compiled)).unwrap();

    // 7 entities in ROADMAP: 3 requirements, a milestone, 2 phases and a decision.
    assert_eq!(parsed["entity_count"].as_u64(), Some(7), "{parsed}");

    let by_kind: std::collections::BTreeMap<&str, u64> = parsed["entity_counts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["kind"].as_str().unwrap(),
                row["count"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        by_kind,
        [
            ("decision", 1),
            ("milestone", 1),
            ("phase", 2),
            ("requirement", 3)
        ]
        .into_iter()
        .collect()
    );
}

#[test]
fn multi_file_project_with_use_imports() {
    let (_project, compiled) = built_on_gsd(&[
        ("requirements.spec", specs::REQUIREMENTS),
        (
            "roadmap.spec",
            r#"
use "requirements"

milestone v1 "First release" {
}

phase 01 "Everything" {
    milestone        v1
    slug             "everything"
    goal             "Every requirement lands"
    requirements     [PARSE-01, EMIT-01, READ-01]
    success_criteria ["It parses", "It emits"]
}
"#,
        ),
    ]);

    // Check succeeds with cross-file references
    assert!(checked(&compiled, CheckOptions::default()).ok());

    // Export includes entities from both files, and the edges across them.
    let parsed = exported(&compiled);
    assert_eq!(parsed["nodes"].as_array().unwrap().len(), 5, "{parsed}");
    let targets: BTreeSet<&str> = parsed["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["label"] == "requirements")
        .map(|e| e["target"].as_str().unwrap())
        .collect();
    assert_eq!(targets, BTreeSet::from(["EMIT-01", "PARSE-01", "READ-01"]));
}
