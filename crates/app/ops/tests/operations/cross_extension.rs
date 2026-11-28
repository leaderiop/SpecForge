use super::compiled_support::{
    built_on_gsd, check_document, checked, exported, specs, trace_document,
};
use specforge_ops::analysis::check::CheckOptions;
use specforge_project::testing::TestProject;
use specforge_test_macros::test as specforge_test;
use std::collections::BTreeSet;

type EdgeSet = BTreeSet<(String, String, String)>;

/// Check `spec` under `@gsd/core` (it must pass), then export its graph's edges.
fn checked_edges(spec: &str) -> EdgeSet {
    let (_project, compiled) = built_on_gsd(&[("main.spec", spec)]);
    assert!(checked(&compiled, CheckOptions::default()).ok());
    let parsed = exported(&compiled);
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
    let set: EdgeSet = edges.iter().cloned().collect();
    assert_eq!(set.len(), edges.len(), "no duplicate edges: {edges:?}");
    set
}

fn edges(list: &[(&str, &str, &str)]) -> EdgeSet {
    list.iter()
        .map(|(s, t, l)| (s.to_string(), t.to_string(), l.to_string()))
        .collect()
}

/// One edge per reference of specs::CROSS_KIND, each written on the field that owns its relation.
fn cross_kind_spec_edges() -> EdgeSet {
    edges(&[
        ("v1/01", "CROSS-01", "requirements"),
        ("v1/01", "v1", "milestone"),
        ("v1/02", "CROSS-02", "requirements"),
        ("v1/02", "v1", "milestone"),
        ("v1/02", "v1/01", "depends_on"),
        ("v1/01/base", "v1/01", "phase"),
    ])
}

/// A milestone and one phase on it holding `requirements`, under `@gsd/core`.
fn phase_holding(requirements: &str) -> String {
    format!(
        "milestone v1 \"V1\" {{\n}}\n\nphase 01 \"P\" {{\n    milestone v1\n    slug \"p\"\n    goal \"g\"\n    \
         requirements {requirements}\n    success_criteria [\"one\", \"two\"]\n}}\n"
    )
}

// --- References across kinds, I004 soft resolution, did-you-mean ---

#[specforge_test(requirement = "FEATURE-109")]
fn cross_kind_references_resolve() {
    assert_eq!(checked_edges(specs::CROSS_KIND), cross_kind_spec_edges());
}

#[specforge_test(requirement = "FEATURE-109")]
fn unresolved_cross_ref_produces_e003() {
    let spec = format!(
        "{}\n{}",
        specs::REQUIREMENTS,
        phase_holding("[PARSE-01, EMIT-01, READ-01, nonexistent_requirement]")
    );
    let (_project, compiled) = built_on_gsd(&[("main.spec", &spec)]);

    let outcome = checked(&compiled, CheckOptions::default());
    assert!(!outcome.ok());
    let diagnostics = check_document(&compiled, CheckOptions::default());
    let e003: Vec<_> = diagnostics.iter().filter(|d| d["code"] == "E003").collect();
    assert_eq!(e003.len(), 1, "{diagnostics:?}");
    assert!(
        e003[0]["message"]
            .as_str()
            .unwrap()
            .contains("'nonexistent_requirement'"),
        "{diagnostics:?}"
    );
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_decision_references_a_phase_of_another_kind() {
    let spec = format!(
        "{}\n{}\ndecision d1 \"D\" {{\n    phase  01\n    text   \"t\"\n    origin context\n}}\n",
        specs::REQUIREMENTS,
        phase_holding("[PARSE-01, EMIT-01, READ-01]")
    );
    let found = checked_edges(&spec);
    assert!(
        found.contains(&("v1/01/d1".into(), "v1/01".into(), "phase".into())),
        "{found:?}"
    );
    assert_eq!(found.len(), 5, "{found:?}");
}

#[specforge_test(requirement = "FEATURE-057")]
fn export_includes_cross_kind_edges() {
    // Every reference of the spec, and nothing else.
    assert_eq!(checked_edges(specs::CROSS_KIND), cross_kind_spec_edges());
}

#[specforge_test(requirement = "FEATURE-130")]
fn trace_crosses_kind_boundaries() {
    let (_project, compiled) = built_on_gsd(&[("main.spec", specs::CROSS_KIND)]);

    let trace = |id: &str| {
        let parsed = trace_document(&compiled, id);
        let ids = |direction: &str| -> BTreeSet<(String, u64)> {
            parsed[direction]
                .as_array()
                .unwrap_or_else(|| panic!("{parsed}"))
                .iter()
                .map(|l| {
                    (
                        l["entity_id"].as_str().unwrap().to_string(),
                        l["depth"].as_u64().unwrap(),
                    )
                })
                .collect()
        };
        (
            parsed["entity_id"].clone(),
            ids("upstream"),
            ids("downstream"),
        )
    };
    let set = |list: &[(&str, u64)]| -> BTreeSet<(String, u64)> {
        list.iter().map(|(id, d)| (id.to_string(), *d)).collect()
    };

    // The decision -phase-> phase 01, which holds a requirement and is on the milestone. Nothing points at the
    // decision.
    let (id, upstream, downstream) = trace("base");
    assert_eq!(id, "v1/01/base");
    assert_eq!(upstream, set(&[]));
    assert_eq!(downstream, set(&[("v1/01", 1), ("CROSS-01", 2), ("v1", 2)]));

    // Phase 01 is the far end of a phase's `depends_on` and of a decision's `phase`: connected across kinds.
    let (id, upstream, downstream) = trace("01");
    assert_eq!(id, "v1/01");
    assert_eq!(upstream, set(&[("v1/02", 1), ("v1/01/base", 1)]));
    assert_eq!(downstream, set(&[("CROSS-01", 1), ("v1", 1)]));
}

#[specforge_test(requirement = "FEATURE-109")]
fn did_you_mean_works_across_entity_kinds() {
    let spec = format!("{}\n{}", specs::REQUIREMENTS, phase_holding("[PARSE-1]"));
    let (_project, compiled) = built_on_gsd(&[("main.spec", &spec)]);

    // gsd/E101 names every requirement in no phase, PARSE-01 included: only the E003's own suggestion is read.
    let e003: Vec<_> = check_document(&compiled, CheckOptions::default())
        .into_iter()
        .filter(|d| d["code"] == "E003")
        .collect();
    assert_eq!(e003.len(), 1, "{e003:?}");
    assert_eq!(
        e003[0]["suggestion"], "did you mean 'PARSE-01'?",
        "{e003:?}"
    );
}

// --- A reference to a kind another builtin declares: `@gsd/core`'s `commit.items_changed` targets `@code/core`'s
// `item`. The field is the harness's (E083 when written by hand) and an item is a collector's fact (E115): both are
// other rules, asserted so the resolution stays the subject. ---

/// A project enabling `extensions` on `spec/main.spec`.
fn on(extensions: &[&str], spec: &str) -> TestProject {
    TestProject::new()
        .enabling(extensions)
        .config(|c| c["spec_root"] = "spec".into())
        .file("spec/main.spec", spec)
}

const ITEMS_CHANGED: &str = "commit c1 \"First\" {\n  items_changed [parse_fn]\n}\n";

#[specforge_test(requirement = "FEATURE-081")]
#[specforge_test(requirement = "FEATURE-109")]
fn gsd_without_code_core_treats_item_references_as_soft() {
    let diagnostics = check_document(
        &on(&specs::GSD, ITEMS_CHANGED).compile(),
        CheckOptions::default(),
    );
    let codes: Vec<&str> = diagnostics
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    // A soft reference is not an error: the only Error is the harness rule on the field.
    assert!(!codes.contains(&"E003"), "{diagnostics:?}");
    let errors: Vec<&str> = diagnostics
        .iter()
        .filter(|d| d["severity"] == "Error")
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert_eq!(errors, ["E083"], "{diagnostics:?}");
    let i004 = diagnostics
        .iter()
        .find(|d| d["code"] == "I004")
        .unwrap_or_else(|| panic!("I004 expected: {diagnostics:?}"));
    assert!(
        i004["message"]
            .as_str()
            .unwrap()
            .contains("targets kind 'item'"),
        "{i004}"
    );

    // With @code/core enabled and the item declared, the same reference resolves.
    let spec = format!("{ITEMS_CHANGED}\nitem parse_fn \"parse\" {{\n}}\n");
    let extensions = [specs::GSD.as_slice(), &["@code/core"]].concat();
    let project = on(&extensions, &spec);
    let compiled = project.compile();
    let codes: Vec<String> = check_document(&compiled, CheckOptions::default())
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect();
    assert!(!codes.iter().any(|c| c == "I004"), "{codes:?}");
    let graph = exported(&compiled);
    assert!(
        graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["source"] == "c1"
                && e["target"] == "parse_fn"
                && e["label"] == "items_changed"),
        "the reference resolves once @code/core is enabled: {graph}"
    );
}

// --- ADR 0117, ADR 0369: the linker names each extension that declares an absent target kind ---

#[specforge_test(requirement = "FEATURE-028")]
fn an_absent_target_kinds_i004_names_the_extension_that_declares_it() {
    let diagnostics = check_document(
        &on(&specs::GSD, ITEMS_CHANGED).compile(),
        CheckOptions::default(),
    );
    let i004: Vec<_> = diagnostics.iter().filter(|d| d["code"] == "I004").collect();
    assert_eq!(i004.len(), 1, "{diagnostics:?}");
    assert!(i004[0]["message"].as_str().unwrap().contains("'item'"));
    assert_eq!(
        i004[0]["suggestion"],
        "enable the extension that declares 'item' with `specforge add @code/core`, or drop the field"
    );
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_wrong_kind_reference_to_an_absent_kind_is_e022_at_the_reference() {
    let spec =
        "commit c1 \"First\" {\n  items_changed [c2, i_missing]\n}\ncommit c2 \"Second\" {\n}\n";
    let diagnostics = check_document(&on(&specs::GSD, spec).compile(), CheckOptions::default());
    let e022: Vec<_> = diagnostics.iter().filter(|d| d["code"] == "E022").collect();
    assert_eq!(e022.len(), 1, "{diagnostics:?}");
    let span = &e022[0]["span"];
    let at = (
        span["start_line"].as_u64(),
        span["start_col"].as_u64(),
        span["end_col"].as_u64(),
    );
    assert_eq!(at, (Some(2), Some(18), Some(20)), "{diagnostics:?}");
    assert!(
        e022[0]["suggestion"]
            .as_str()
            .is_some_and(|s| s.contains("specforge add @code/core")),
        "{diagnostics:?}"
    );
    // The missing one is soft, as when no item is named at all.
    assert!(
        diagnostics
            .iter()
            .any(|d| d["code"] == "I004" && d["message"].as_str().unwrap().contains("'i_missing'")),
        "{diagnostics:?}"
    );
}
