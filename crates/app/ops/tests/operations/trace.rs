use specforge_common::{SourceSpan, Sym};
use specforge_graph::{Edge, Graph, Node};
use specforge_ops::read::trace::{Follow, Target, TraceExpectations, TraceLinkStatus, trace};
use specforge_registry::RegistryBuild;

use crate::view_support::{Assembled, Viewed, chain, chain_in, every_chain, plain};
use specforge_test::prelude::*;

fn span() -> SourceSpan {
    SourceSpan {
        file: Sym::new("test.spec"),
        start_line: 1,
        start_col: 0,
        end_line: 1,
        end_col: 0,
    }
}

fn node(id: &str, kind: &str) -> Node {
    Node {
        title: Some(format!("Title {}", id)),
        ..Node::new(id, kind, span())
    }
}

/// a -> b -> c (linear chain)
fn build_chain() -> Graph {
    let mut graph = Graph::new();
    graph.add_node(node("a", "behavior"));
    graph.add_node(node("b", "behavior"));
    graph.add_node(node("c", "invariant"));
    graph.add_edge(Edge {
        source: "a".into(),
        target: "b".into(),
        label: "depends_on".into(),
    });
    graph.add_edge(Edge {
        source: "b".into(),
        target: "c".into(),
        label: "invariants".into(),
    });
    graph
}

// B:compute_traceability_chain — verify unit "trace from entity shows upstream and downstream connections"
#[specforge_test(requirement = "FEATURE-130")]
fn trace_shows_upstream_and_downstream() {
    let graph = build_chain();
    let trace = chain(&graph, "b");

    assert!(
        trace.upstream.iter().any(|l| l.entity_id == "a"),
        "upstream should include a"
    );
    assert!(
        trace.downstream.iter().any(|l| l.entity_id == "c"),
        "downstream should include c"
    );
}

// B:compute_traceability_chain — verify unit "trace shows full chain depth"
#[specforge_test(requirement = "FEATURE-130")]
fn trace_shows_full_chain_depth() {
    let mut graph = build_chain();
    graph.add_node(node("d", "event"));
    graph.add_edge(Edge {
        source: "c".into(),
        target: "d".into(),
        label: "produces".into(),
    });

    let trace = chain(&graph, "a");
    // a is root, so no upstream, downstream = b, c, d
    assert!(trace.upstream.is_empty());
    let ids: Vec<&str> = trace
        .downstream
        .iter()
        .map(|l| l.entity_id.as_str())
        .collect();
    assert!(ids.contains(&"b"));
    assert!(ids.contains(&"c"));
    assert!(ids.contains(&"d"));
}

// B:compute_traceability_chain — verify unit "trace from entity shows upstream and downstream connections"
// (error case: nonexistent entity returns error)
#[specforge_test(requirement = "FEATURE-130")]
fn trace_nonexistent_entity_returns_error() {
    let graph = build_chain();
    let project = Assembled::over(RegistryBuild::default()).graph(graph);
    let result = trace(&project.view(), Target::Entity("absent"), Follow::Declared);
    assert!(result.is_err());
}

// B:serialize_traceability_data — verify unit "output conforms to Graph Protocol schema"
#[specforge_test(requirement = "FEATURE-130")]
fn trace_serializes_to_json() {
    let graph = build_chain();
    let project = Assembled::over(RegistryBuild::default()).graph(graph);
    let outcome = trace(&project.view(), Target::Entity("b"), Follow::Declared).unwrap();
    let json = serde_json::to_string_pretty(&plain(outcome)).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(parsed["entity_id"], "b");
    assert!(parsed["upstream"].is_array());
    assert!(parsed["downstream"].is_array());
    assert!(parsed["schema_version"].is_string());
}

// B:compute_traceability_chain — verify unit "trace from entity shows upstream and downstream connections"
// (edge case: leaf has upstream only)
#[specforge_test(requirement = "FEATURE-130")]
fn trace_on_leaf_has_upstream_only() {
    let graph = build_chain();
    let trace = chain(&graph, "c");

    assert!(!trace.upstream.is_empty(), "leaf should have upstream");
    assert!(
        trace.downstream.is_empty(),
        "leaf should have no downstream"
    );
}

// B:compute_traceability_chain — verify unit "trace from entity shows upstream and downstream connections"
// (edge case: root has downstream only)
#[specforge_test(requirement = "FEATURE-130")]
fn trace_on_root_has_downstream_only() {
    let graph = build_chain();
    let trace = chain(&graph, "a");

    assert!(trace.upstream.is_empty(), "root should have no upstream");
    assert!(!trace.downstream.is_empty(), "root should have downstream");
}

// B:serialize_traceability_data — verify unit "full trace covers all root entities across registered edge types"
#[specforge_test(requirement = "FEATURE-130")]
fn tracing_every_entity_covers_all_root_entities() {
    let graph = build_chain();
    let traces = crate::view_support::every_chain_list(&graph, RegistryBuild::default());
    // All 3 entities should have a trace
    assert_eq!(traces.len(), 3);
    let ids: Vec<&str> = traces.iter().map(|t| t.entity_id.as_str()).collect();
    assert!(ids.contains(&"a"));
    assert!(ids.contains(&"b"));
    assert!(ids.contains(&"c"));
}

// B:serialize_traceability_data — verify unit "output conforms to Graph Protocol schema"
#[specforge_test(requirement = "FEATURE-130")]
fn every_trace_serializes_as_json_array() {
    let graph = build_chain();
    let traces = every_chain(&graph, RegistryBuild::default());
    let json = serde_json::to_string_pretty(&traces).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(parsed["schema_version"].is_string());
    assert!(parsed["traces"].is_array());
    assert_eq!(parsed["traces"].as_array().unwrap().len(), 3);
}

fn expectations() -> TraceExpectations {
    TraceExpectations::of(&crate::trace_support::build())
}

/// The missing links of a chain as (from, edge_label, expected_kind).
fn missing(chain: &specforge_ops::read::trace::TraceChain) -> Vec<(&str, &str, &str)> {
    chain
        .missing
        .iter()
        .map(|m| {
            assert_eq!(m.status, TraceLinkStatus::Missing);
            (
                m.from.as_str(),
                m.edge_label.as_str(),
                m.expected_kind.as_str(),
            )
        })
        .collect()
}

// B:compute_traceability_chain — verify unit "missing link in chain is flagged"
#[specforge_test(requirement = "FEATURE-130")]
fn trace_missing_link_flagged() {
    // b -features-> a: b declares no invariant, which its kind expects.
    let mut graph = Graph::new();
    graph.add_node(node("a", "feature"));
    graph.add_node(node("b", "behavior"));
    graph.add_edge(Edge {
        source: "b".into(),
        target: "a".into(),
        label: "features".into(),
    });

    let trace = chain_in(&graph, crate::trace_support::build(), "b").unwrap();
    assert_eq!(missing(&trace), vec![("b", "invariants", "invariant")]);
    let gap = &trace.missing[0];
    assert_eq!(gap.from_kind, "behavior");
    assert_eq!(gap.edge_type.as_deref(), Some("behavior_invariants"));
    assert_eq!(gap.depth, 1);
    assert!(!gap.required);
    // The resolved links are unchanged and say so.
    assert_eq!(trace.downstream.len(), 1);
    assert_eq!(trace.downstream[0].status, TraceLinkStatus::Resolved);

    // Declaring the invariant closes the gap.
    graph.add_node(node("i", "invariant"));
    graph.add_edge(Edge {
        source: "b".into(),
        target: "i".into(),
        label: "invariants".into(),
    });
    let trace = chain_in(&graph, crate::trace_support::build(), "b").unwrap();
    assert!(trace.missing.is_empty(), "{:?}", trace.missing);

    // A feature expects nothing (its behaviors write the link); a behavior
    // that links nothing misses both.
    graph.add_node(node("lonely", "feature"));
    graph.add_node(node("orphan", "behavior"));
    let lonely = chain_in(&graph, crate::trace_support::build(), "lonely").unwrap();
    assert_eq!(missing(&lonely), vec![]);
    let orphan = chain_in(&graph, crate::trace_support::build(), "orphan").unwrap();
    assert_eq!(
        missing(&orphan),
        vec![
            ("orphan", "features", "feature"),
            ("orphan", "invariants", "invariant"),
        ]
    );
}

// B:compute_traceability_chain — the expected edges come from the
// registries alone.
#[specforge_test(requirement = "FEATURE-130")]
fn trace_expectations_come_from_the_registries() {
    let expected = expectations();
    let labels = |kind: &str| -> Vec<String> {
        expected
            .for_kind(kind)
            .iter()
            .map(|e| e.label.clone())
            .collect()
    };
    // ports: its kind isn't loaded. depends_on: a self-relation.
    // satisfies: another extension's. contract: not a reference.
    assert_eq!(labels("behavior"), vec!["features", "invariants"]);
    assert!(labels("feature").is_empty());
    assert!(labels("invariant").is_empty());
    let features = &expected.for_kind("behavior")[0];
    assert_eq!(features.target_kind, "feature");

    // A required reference is expected wherever it comes from.
    let expected = TraceExpectations::of(&crate::trace_support::build_with_required_parent());
    let parent = expected
        .for_kind("behavior")
        .iter()
        .find(|e| e.label == "parent")
        .expect("required reference is expected");
    assert!(parent.required);

    // No extensions, no expectations.
    assert!(TraceExpectations::of(&specforge_registry::build_registries(vec![])).is_empty());
}

// B:compute_traceability_chain — the other side of a relation is derived.
#[specforge_test(requirement = "FEATURE-130")]
fn the_other_side_of_a_relation_is_upstream() {
    let mut graph = Graph::new();
    graph.add_node(node("a", "feature"));
    graph.add_node(node("b", "behavior"));
    graph.add_edge(Edge {
        source: "b".into(),
        target: "a".into(),
        label: "features".into(),
    });
    let trace = chain_in(&graph, crate::trace_support::build(), "a").unwrap();
    assert_eq!(trace.upstream.len(), 1);
    assert_eq!(trace.upstream[0].entity_id, "b");
    assert_eq!(trace.upstream[0].edge_label, "features");
    assert!(trace.missing.is_empty(), "{:?}", trace.missing);
}

// B:read_views_over_the_project_view — verify unit "the reach of some entities is every entity their trace chains reach, the seeds included, and its unverified entities are those that count toward coverage and are not proven"
#[specforge_test(requirement = "FEATURE-025")]
#[specforge_test(requirement = "FEATURE-064")]
#[specforge_test(requirement = "FEATURE-130")]
fn reach_lists_what_the_chains_reach_and_what_owes_proof() {
    let mut project = Assembled::over(crate::view_support::registries(&["behavior"], &["feature"]))
        .source(
            "behavior alpha \"A\" {\n  verify unit \"test alpha\"\n}\n\nfeature beta \"B\" {\n}\n",
        );
    project.graph_mut().add_edge(Edge {
        source: "alpha".into(),
        target: "beta".into(),
        label: "features".into(),
    });

    let affected = specforge_ops::read::trace::affected(&project.view(), ["beta"]).unwrap();
    assert_eq!(affected.entities, ["alpha", "beta"]);
    // alpha's standing counts; beta, a feature, is not testable.
    assert_eq!(affected.owing, ["alpha"]);

    // The list is the standing's: a passing recorded test changes nothing.
    let project = {
        project.record_passing(&[("alpha", "test alpha")]);
        project
    };
    let affected = specforge_ops::read::trace::affected(&project.view(), ["beta"]).unwrap();
    assert_eq!(affected.owing, ["alpha"]);

    let refused = specforge_ops::read::trace::affected(&project.view(), ["nope"]).unwrap_err();
    assert_eq!(refused.code, "E003", "{refused:?}");
}

/// The end-to-end trace tests, which `specforge-cli` ran through the binary: the same requests, over a compiled
/// project.
mod compiled {
    use crate::compiled_support::{
        TestProject, built, built_on_gsd, exported_as, specs, trace_document, traced,
    };
    use specforge_ops::read::export::Format;
    use specforge_ops::read::trace::Target;
    use specforge_project::CompiledProject;
    use specforge_test_macros::test as specforge_test;
    use std::collections::BTreeSet;

    /// One direction of a trace: its (entity_id, depth) links, in order.
    type Links = Vec<(String, u64)>;

    /// `specforge trace <id>`: (upstream, downstream).
    fn trace(project: &CompiledProject, id: &str) -> (Links, Links) {
        let parsed = trace_document(project, id);
        assert_eq!(parsed["entity_id"], id);
        let links = |direction: &str| {
            parsed[direction]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| {
                    (
                        l["entity_id"].as_str().unwrap().to_string(),
                        l["depth"].as_u64().unwrap(),
                    )
                })
                .collect()
        };
        (links("upstream"), links("downstream"))
    }

    fn links(list: &[(&str, u64)]) -> Links {
        list.iter().map(|(id, d)| (id.to_string(), *d)).collect()
    }

    /// The links as a set, after checking none repeats.
    fn once_each(list: &Links) -> BTreeSet<(String, u64)> {
        let set: BTreeSet<_> = list.iter().cloned().collect();
        assert_eq!(set.len(), list.len(), "a node is visited twice: {list:?}");
        set
    }

    // --- Trace depth tests ---

    #[specforge_test(requirement = "FEATURE-130")]
    fn trace_isolated_entity_has_empty_upstream_and_downstream() {
        let spec = format!("{}\n{}", specs::LONE, specs::PHASE_CHAIN);
        let (_project, compiled) = built_on_gsd(&[("main.spec", &spec)]);

        // Unconnected: nothing either way.
        assert_eq!(trace(&compiled, "lone"), (links(&[]), links(&[])));
        assert_eq!(trace(&compiled, "stray"), (links(&[]), links(&[])));
        // 02 -depends_on-> 01: each sees the other on its own side.
        assert!(trace(&compiled, "v1/01").0.contains(&("v1/02".into(), 1)));
        assert!(trace(&compiled, "v1/02").1.contains(&("v1/01".into(), 1)));
    }

    #[specforge_test(requirement = "FEATURE-130")]
    fn trace_linear_chain_shows_correct_depths() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::PHASE_CHAIN)]);

        // 02 -depends_on-> 01, and 01 holds CHAIN-01 and is on v1: one hop each way.
        let (upstream, downstream) = trace(&compiled, "v1/01");
        assert_eq!(upstream, links(&[("v1/02", 1)]));
        assert_eq!(downstream, links(&[("CHAIN-01", 1), ("v1", 1)]));
    }

    #[test]
    fn trace_includes_edge_labels() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::PHASE_CHAIN)]);

        let parsed = trace_document(&compiled, "v1/01");
        let label = |direction: &str| -> Vec<String> {
            parsed[direction]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["edge_label"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(label("upstream"), ["depends_on"]);
        assert_eq!(label("downstream"), ["requirements", "milestone"]);
    }

    /// The cycle's diagnostics (positive control): W061 names the three phases in order, gsd/E102 each of them.
    fn assert_cycle_reported(compiled: &CompiledProject) {
        let diagnostics = compiled.diagnostics();
        let w061: Vec<&str> = diagnostics
            .iter()
            .filter(|d| d.code == "W061")
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            w061,
            ["reference cycle detected: v1/01 -> v1/02 -> v1/03 -> v1/01"]
        );
        for phase in ["v1/01", "v1/02", "v1/03"] {
            let on_cycle = format!("phase '{phase}' is on a dependency cycle");
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.code == "gsd/E102" && d.message == on_cycle),
                "{diagnostics:?}"
            );
        }
    }

    #[specforge_test(requirement = "INVARIANT-054")]
    fn trace_handles_cycles_without_hanging() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::PHASE_CYCLE)]);
        assert_cycle_reported(&compiled);

        // Edges: 01 -> 02, 02 -> 03, 03 -> 01, each phase -> v1. From 03 the cycle is walked both ways, each other
        // node once, and the walk stops rather than coming back to 03.
        let (upstream, downstream) = trace(&compiled, "v1/03");
        assert_eq!(
            once_each(&upstream),
            BTreeSet::from([("v1/02".to_string(), 1), ("v1/01".to_string(), 2)])
        );
        assert_eq!(
            once_each(&downstream),
            BTreeSet::from([
                ("v1/01".to_string(), 1),
                ("v1".to_string(), 1),
                ("v1/02".to_string(), 2)
            ])
        );
    }

    #[specforge_test(requirement = "INVARIANT-054")]
    fn trace_cycle_visits_each_node_once() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::PHASE_CYCLE)]);
        assert_cycle_reported(&compiled);

        // Upstream of 01: 03 points at it, 02 points at that. Downstream: 01 -> 02 -> 03, whose edge leads back.
        let (upstream, downstream) = trace(&compiled, "v1/01");
        assert_eq!(
            once_each(&upstream),
            BTreeSet::from([("v1/03".to_string(), 1), ("v1/02".to_string(), 2)])
        );
        assert_eq!(
            once_each(&downstream),
            BTreeSet::from([
                ("v1/02".to_string(), 1),
                ("v1".to_string(), 1),
                ("v1/03".to_string(), 2)
            ])
        );
    }

    #[specforge_test(requirement = "INVARIANT-054")]
    fn trace_deterministic_output() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::PHASE_CHAIN)]);

        let stdout1 = trace_document(&compiled, "v1/02").to_string();
        let stdout2 = trace_document(&compiled, "v1/02").to_string();
        assert_eq!(stdout1, stdout2, "trace output should be deterministic");
        assert!(stdout1.contains("CHAIN-01"), "{stdout1}");
    }

    #[specforge_test(requirement = "FEATURE-130")]
    fn trace_root_entity_has_no_upstream() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::PHASE_CHAIN)]);

        // 02 is a root: nothing points at it, but it reaches the milestone, 01 and, through 01, the requirement.
        let (upstream, downstream) = trace(&compiled, "v1/02");
        assert_eq!(upstream, links(&[]), "02 should have no upstream");
        assert_eq!(
            downstream,
            links(&[("v1", 1), ("v1/01", 1), ("CHAIN-01", 2)])
        );

        // 01: only 02 points at it.
        let (upstream, _) = trace(&compiled, "v1/01");
        assert_eq!(upstream, links(&[("v1/02", 1)]));

        // stray has no references either way.
        assert_eq!(trace(&compiled, "stray"), (links(&[]), links(&[])));
    }

    #[specforge_test(requirement = "FEATURE-130")]
    fn trace_leaf_entity_has_no_downstream() {
        let (_project, compiled) = built(&[(
            "main.spec",
            r#"
feature alpha "A" { problem "p" solution "s" }
behavior beta "B" { contract "first" features [alpha] }
"#,
        )]);

        // alpha has no outgoing edges (it's a leaf), but beta points to it
        let parsed = trace_document(&compiled, "alpha");
        assert_eq!(parsed["entity_id"], "alpha");
        assert_eq!(
            parsed["downstream"].as_array().unwrap().len(),
            0,
            "alpha should have no downstream"
        );
        assert!(
            !parsed["upstream"].as_array().unwrap().is_empty(),
            "alpha should have upstream (beta)"
        );
    }

    #[test]
    fn trace_multi_kind_chain_preserves_entity_kind() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::PHASE_CHAIN)]);

        let parsed = trace_document(&compiled, "v1/01");
        assert_eq!(parsed["entity_kind"], "phase");
        let kinds = |direction: &str| -> Vec<(String, String)> {
            parsed[direction]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| {
                    (
                        l["entity_id"].as_str().unwrap().to_string(),
                        l["entity_kind"].as_str().unwrap().to_string(),
                    )
                })
                .collect()
        };
        assert_eq!(kinds("upstream"), [("v1/02".into(), "phase".into())]);
        assert_eq!(
            kinds("downstream"),
            [
                ("CHAIN-01".into(), "requirement".into()),
                ("v1".into(), "milestone".into())
            ]
        );
    }

    // --- Missing links ---

    /// specs::UNLINKED under `@gsd/core`: decision `pay_once` is on phase `01`, `refund_later` and requirement
    /// `REFUND-01` are linked to nothing.
    fn gap_project() -> (TestProject, CompiledProject) {
        built_on_gsd(&[("main.spec", specs::UNLINKED)])
    }

    /// `specforge trace [entity]`'s document: one entity's chain, or every entity's.
    fn run_trace(project: &CompiledProject, args: &[&str]) -> serde_json::Value {
        match args {
            [] => serde_json::to_value(traced(project, Target::Every)).unwrap(),
            [id] => trace_document(project, id),
            _ => unreachable!("one entity or none"),
        }
    }

    /// A chain's missing links as (from, edge_label, edge_type, expected_kind),
    /// after checking each is marked missing at depth 1.
    fn missing_links(chain: &serde_json::Value) -> Vec<(String, String, String, String)> {
        chain["missing"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                assert_eq!(m["status"], "missing");
                assert_eq!(m["depth"], 1);
                (
                    m["from"].as_str().unwrap().to_string(),
                    m["edge_label"].as_str().unwrap().to_string(),
                    m["edge_type"].as_str().unwrap().to_string(),
                    m["expected_kind"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    fn gap(
        from: &str,
        label: &str,
        edge_type: &str,
        kind: &str,
    ) -> (String, String, String, String) {
        (
            from.to_string(),
            label.to_string(),
            edge_type.to_string(),
            kind.to_string(),
        )
    }

    #[specforge_test(requirement = "FEATURE-130")]
    fn trace_json_flags_missing_links() {
        let (_project, compiled) = gap_project();

        // pay_once has its phase: only the plan `@gsd/core` declares a decision may reach is missing.
        let pay = run_trace(&compiled, &["v1/01/pay_once"]);
        assert_eq!(
            missing_links(&pay),
            [gap("v1/01/pay_once", "plan", "DecisionPlan", "plan")]
        );
        for link in pay["downstream"].as_array().unwrap() {
            assert_eq!(link["status"], "resolved");
        }

        // refund_later also lacks its phase.
        let refund = run_trace(&compiled, &["refund_later"]);
        assert_eq!(
            missing_links(&refund),
            [
                gap("refund_later", "phase", "DecisionPhase", "phase"),
                gap("refund_later", "plan", "DecisionPlan", "plan"),
            ]
        );

        // A phase's `depends_on` points at phases: a hierarchy, not an expected edge.
        let checkout = run_trace(&compiled, &["v1/01"]);
        assert_eq!(missing_links(&checkout), vec![]);

        // The requirement linked to nothing is check's gsd/E101; its trace is its route's.
        let e101: Vec<String> = compiled
            .diagnostics()
            .into_iter()
            .filter(|d| d.code.starts_with("gsd/"))
            .map(|d| format!("{} {}", d.code, d.message))
            .collect();
        assert_eq!(e101, ["gsd/E101 requirement 'REFUND-01' is in no phase"]);
        let unlinked = run_trace(&compiled, &["REFUND-01"]);
        assert_eq!(unlinked["route"], "gsd/requirement-thread", "{unlinked}");
        assert_eq!(
            unlinked["missing"],
            serde_json::json!(["plan", "deliverable"])
        );

        // With no extensions loaded nothing is expected, so nothing is missing.
        let (_bare_project, bare) = built(&[("main.spec", specs::LONE)]);
        let isolated = run_trace(&bare, &["lone"]);
        assert_eq!(isolated["missing"], serde_json::json!([]));
    }

    #[specforge_test(requirement = "FEATURE-130")]
    fn trace_without_entity_serializes_every_chain_with_its_gaps() {
        let (_project, compiled) = gap_project();

        let all = run_trace(&compiled, &[]);
        assert!(all["schema_version"].is_string());
        let traces = all["traces"].as_array().unwrap();
        let ids: Vec<&str> = traces
            .iter()
            .map(|t| t["entity_id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                "PAY-01",
                "REFUND-01",
                "refund_later",
                "v1",
                "v1/01",
                "v1/01/pay_once"
            ]
        );

        // Each chain carries the same gaps as its own trace.
        for trace in traces {
            let id = trace["entity_id"].as_str().unwrap();
            let single = run_trace(&compiled, &[id]);
            assert_eq!(trace["missing"], single["missing"], "{id}");
        }
        assert_eq!(missing_links(&traces[2]).len(), 2);
        assert_eq!(missing_links(&traces[5]).len(), 1);
    }

    /// `@gsd/core` loaded. main.spec: phase `01` writes a requirement and a quoted requirement that do not exist,
    /// phase `02` writes its requirements empty, decision `charge` writes a phase that does not exist.
    /// inherited.spec: phase `03` inherits a requirement that does not exist from its file's defaults.
    const UNRESOLVED: [(&str, &str); 2] = [
        (
            "main.spec",
            "milestone v1 \"V1\" {\n}\n\n\
             phase 01 \"Pay\" {\n    milestone v1\n    slug \"pay\"\n    goal \"g\"\n    requirements [nowhere, \"nothing\"]\n    success_criteria [\"one\", \"two\"]\n}\n\n\
             phase 02 \"Refund\" {\n    milestone v1\n    slug \"refund\"\n    goal \"g\"\n    requirements []\n    success_criteria [\"one\", \"two\"]\n}\n\n\
             decision charge \"Charge\" {\n    phase  gone\n    text   \"t\"\n    origin context\n}\n",
        ),
        (
            "inherited.spec",
            "use \"main\"\n\ndefaults phase {\n    requirements [nowhere_inherited]\n}\n\n\
             phase 03 \"Void\" {\n    milestone v1\n    slug \"void\"\n    goal \"g\"\n    success_criteria [\"one\", \"two\"]\n}\n",
        ),
    ];

    #[specforge_test(requirement = "FEATURE-130")]
    fn a_field_that_writes_an_unresolved_reference_has_no_missing_link() {
        let (_project, compiled) = built_on_gsd(&UNRESOLVED);
        // Each unresolved reference is check's E003.
        let unresolved: Vec<String> = compiled
            .diagnostics()
            .into_iter()
            .filter(|d| d.code == "E003")
            .map(|d| d.message.into())
            .collect();
        for id in ["nowhere", "nothing", "nowhere_inherited", "gone"] {
            assert!(
                unresolved.iter().any(|m| m.contains(&format!("'{id}'"))),
                "{unresolved:?}"
            );
        }

        let labels = |id: &str| -> Vec<String> {
            missing_links(&run_trace(&compiled, &[id]))
                .into_iter()
                .map(|(_, label, _, _)| label)
                .collect()
        };
        // 01 writes its requirements, none resolving: nothing is missing.
        assert_eq!(labels("v1/01"), Vec::<String>::new());
        // An empty list writes nothing.
        assert_eq!(labels("v1/02"), ["requirements"]);
        // An inherited value is written.
        assert_eq!(labels("v1/03"), Vec::<String>::new());
        // charge writes its phase, unresolved: only the plan it leaves out is missing.
        assert_eq!(labels("charge"), ["plan"]);

        // The review document lists the same references, unresolved.
        let markdown = exported_as(&compiled, Format::Markdown);
        assert!(
            markdown.contains("| requirements | `nowhere` | — | *unresolved* |"),
            "{markdown}"
        );
        assert!(
            markdown.contains("| requirements | `nothing` | — | *unresolved* |"),
            "{markdown}"
        );
    }

    #[specforge_test(requirement = "FEATURE-130")]
    fn a_derived_fields_edge_is_its_link() {
        // `@test/vocabulary` derives `port.types` from the method signatures: `store` writes no `types`, but its
        // method's `Receipt` is the link; `bare` has no method, so its `types` is missing.
        let compiled = crate::vocabulary::compile(&[(
            "main.spec",
            "port store \"Store\" {\n    direction outbound\n    method load(id: string) -> Receipt\n}\n\n\
             port bare \"Bare\" {\n    direction outbound\n}\n\n\
             type Receipt \"Receipt\" {\n    total string\n}\n",
        )]);
        // The vocabulary names no edge type, so the rows are read by their label alone.
        let labels = |id: &str| -> Vec<String> {
            let chain = run_trace(&compiled.project, &[id]);
            let missing = chain["missing"].as_array().unwrap();
            missing
                .iter()
                .map(|m| m["edge_label"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(labels("bare"), ["types"]);
        assert_eq!(labels("store"), Vec::<String>::new());
    }

    #[specforge_test(requirement = "FEATURE-130")]
    fn trace_output_includes_schema_version() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::LONE)]);

        let parsed = trace_document(&compiled, "lone");
        assert!(
            parsed["schema_version"].is_string(),
            "trace output must include schema_version field"
        );
        assert!(!parsed["schema_version"].as_str().unwrap().is_empty());
    }
}
