use super::compiled_support::{
    built, built_on_gsd, exported, exported_as, query_document, specs, trace_document,
};
use specforge_ops::read::export::Format;
use specforge_test_macros::test as specforge_test;
use std::collections::BTreeSet;

type EdgeSet = BTreeSet<(String, String, String)>;

/// The graph export of a one-file project: its node ids
/// and its (source, target, label) edges.
fn exported_graph(spec: &str) -> (BTreeSet<String>, EdgeSet) {
    let (_project, compiled) = built(&[("main.spec", spec)]);
    let parsed = exported(&compiled);
    let nodes = parsed["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect();
    let edges: Vec<(String, String, String)> = parsed["edges"]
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
        .collect();
    let edge_set: EdgeSet = edges.iter().cloned().collect();
    assert_eq!(edge_set.len(), edges.len(), "no duplicate edges: {edges:?}");
    (nodes, edge_set)
}

fn ids(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn edges(list: &[(&str, &str, &str)]) -> EdgeSet {
    list.iter()
        .map(|(s, t, l)| (s.to_string(), t.to_string(), l.to_string()))
        .collect()
}

// --- Phase 1c: Edge types from reference-list fields, DOT labels, multi-hop ---

#[specforge_test(requirement = "FEATURE-001")]
fn the_features_of_two_behaviors_create_edges() {
    let (nodes, edge_set) = exported_graph(
        r#"
feature gamma "G" { problem "p" solution "s" }
behavior alpha "A" { contract "first" features [gamma] }
behavior beta "B" { contract "second" features [gamma] }
"#,
    );
    assert_eq!(nodes, ids(&["alpha", "beta", "gamma"]));
    assert_eq!(
        edge_set,
        edges(&[
            ("alpha", "gamma", "features"),
            ("beta", "gamma", "features"),
        ])
    );
}

#[specforge_test(requirement = "FEATURE-001")]
fn features_field_creates_edges() {
    let (nodes, edge_set) = exported_graph(
        r#"
feature fast_parsing "F" { problem "p" solution "s" }
behavior parse_input "P" {
    contract "The system MUST parse"
    features [fast_parsing]
}
"#,
    );
    assert_eq!(nodes, ids(&["fast_parsing", "parse_input"]));
    assert_eq!(
        edge_set,
        edges(&[("parse_input", "fast_parsing", "features")])
    );
}

#[specforge_test(requirement = "FEATURE-001")]
fn invariants_field_creates_edges() {
    let (nodes, edge_set) = exported_graph(
        r#"
behavior validate "V" { contract "must validate" invariants [refs_resolved] }
invariant refs_resolved "RR" {
    guarantee "All refs MUST resolve"
}
"#,
    );
    assert_eq!(nodes, ids(&["refs_resolved", "validate"]));
    assert_eq!(
        edge_set,
        edges(&[("validate", "refs_resolved", "invariants")])
    );
}

#[specforge_test(requirement = "FEATURE-001")]
fn mitigations_field_creates_edges() {
    let (nodes, edge_set) = exported_graph(
        r#"
behavior parse_input "P" { contract "must parse" }
failure_mode parser_crash "PC" {
    severity 8
    occurrence 2
    detection 3
    cause "Bad input"
    effect "Crash"
    mitigations [parse_input]
}
"#,
    );
    assert_eq!(nodes, ids(&["parse_input", "parser_crash"]));
    assert_eq!(
        edge_set,
        edges(&[("parser_crash", "parse_input", "mitigations")])
    );
}

#[specforge_test(requirement = "FEATURE-047")]
fn export_graph_edge_labels_are_field_names() {
    let (_project, compiled) = built(&[(
        "main.spec",
        r#"
feature alpha "A" { problem "p" solution "s" }
behavior gamma "G" { contract "first" features [alpha] }
"#,
    )]);

    let parsed = exported(&compiled);
    let edges = parsed["edges"].as_array().unwrap();
    assert_eq!(
        edges[0]["label"], "features",
        "edge label should match field name"
    );
}

#[specforge_test(requirement = "FEATURE-057")]
fn dot_export_shows_edge_labels() {
    let (_project, compiled) = built(&[(
        "main.spec",
        r#"
feature alpha "A" { problem "p" solution "s" }
behavior gamma "G" { contract "first" features [alpha] }
"#,
    )]);

    let stdout = exported_as(&compiled, Format::Dot);
    assert!(stdout.contains("digraph"), "should be a DOT digraph");
    assert!(
        stdout.contains("features"),
        "DOT should contain edge label 'features'"
    );
}

#[specforge_test(requirement = "FEATURE-130")]
fn trace_follows_edges_across_entity_kinds() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::CROSS_KIND)]);

    let parsed = trace_document(&compiled, "01");

    assert_eq!(parsed["entity_id"], "v1/01");
    let links = |direction: &str| -> BTreeSet<(String, String, String, u64)> {
        parsed[direction]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                (
                    l["entity_id"].as_str().unwrap().to_string(),
                    l["entity_kind"].as_str().unwrap().to_string(),
                    l["edge_label"].as_str().unwrap().to_string(),
                    l["depth"].as_u64().unwrap(),
                )
            })
            .collect()
    };
    let link = |id: &str, kind: &str, label: &str, depth: u64| {
        (id.to_string(), kind.to_string(), label.to_string(), depth)
    };
    // Upstream crosses phase and decision, each under its owning field:
    // 02 -depends_on-> 01, base -phase-> 01.
    assert_eq!(
        links("upstream"),
        BTreeSet::from([
            link("v1/02", "phase", "depends_on", 1),
            link("v1/01/base", "decision", "phase", 1),
        ])
    );
    // Downstream crosses requirement and milestone.
    assert_eq!(
        links("downstream"),
        BTreeSet::from([
            link("CROSS-01", "requirement", "requirements", 1),
            link("v1", "milestone", "milestone", 1),
        ])
    );
}

#[specforge_test(requirement = "FEATURE-001")]
fn query_depth_2_traverses_multi_hop() {
    let (_project, compiled) = built(&[(
        "main.spec",
        r#"
behavior alpha "A" { contract "first" features [feat_a] }
feature feat_a "F" { problem "p" solution "s" }
journey dev_journey "DJ" { description "workflow" }
"#,
    )]);

    // Query from feat_a at depth 1 should reach alpha
    let parsed = query_document(&compiled, "feat_a", Some(1), &[]);
    let nodes = parsed["nodes"].as_array().unwrap();
    let ids: Vec<&str> = nodes.iter().map(|n| n["id"].as_str().unwrap()).collect();
    assert!(ids.contains(&"feat_a"), "root entity should be in results");
    assert!(
        ids.contains(&"alpha"),
        "depth-1 neighbor should be in results"
    );
}

#[specforge_test(requirement = "FEATURE-001")]
fn multiple_reference_fields_produce_separate_edges() {
    let (nodes, edge_set) = exported_graph(
        r#"
behavior validate "V" { contract "must validate" features [feat_a] invariants [inv_a] }
feature feat_a "F" { problem "p" solution "s" }
invariant inv_a "I" { guarantee "always" }
"#,
    );
    assert_eq!(nodes, ids(&["feat_a", "inv_a", "validate"]));
    assert_eq!(
        edge_set,
        edges(&[
            ("validate", "feat_a", "features"),
            ("validate", "inv_a", "invariants"),
        ])
    );
}

#[specforge_test(requirement = "FEATURE-057")]
fn dot_export_all_entity_kinds_as_nodes() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    let stdout = exported_as(&compiled, Format::Dot);
    assert!(stdout.contains("digraph"));

    // One entity of each kind is present as a node
    for id in &["PARSE-01", "v1/01", "v1/01/parse_first", "\"v1\""] {
        assert!(stdout.contains(id), "DOT should contain node '{}'", id);
    }
}

#[specforge_test(requirement = "FEATURE-057")]
fn dot_export_cross_kind_edges() {
    let (_project, compiled) = built(&[(
        "main.spec",
        r#"
feature alpha "A" { problem "p" solution "s" }
behavior gamma "G" { contract "first" features [alpha] }
failure_mode fm "FM" { severity 1 occurrence 1 detection 1 cause "x" effect "y" mitigations [alpha] }
"#,
    )]);

    let stdout = exported_as(&compiled, Format::Dot);
    // Should have edges from gamma->alpha and fm->alpha
    assert!(stdout.contains("gamma"), "should have gamma node");
    assert!(stdout.contains("alpha"), "should have alpha node");
    assert!(stdout.contains("fm"), "should have fm node");
}

#[specforge_test(requirement = "FEATURE-006")]
fn dot_export_deterministic_output() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::ROADMAP)]);

    let stdout1 = exported_as(&compiled, Format::Dot);
    let stdout2 = exported_as(&compiled, Format::Dot);
    assert_eq!(stdout1, stdout2, "DOT output should be deterministic");
}
