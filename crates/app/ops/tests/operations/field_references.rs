//! What a field's value references is decided by the field's declared type (ADR 0093), not by how the value was
//! written; a field its kind does not declare links nothing (W020, or E079 on a relation's other side). The live
//! tests at the end hold that rule and its declared control. The texts are typed by `@test/glossary`, an in-process
//! fake declaring only the kinds, fields and rules they use.

use super::compiled_support::{TestProject, analyzed, check_document, exported};
use serde_json::Value;
use specforge_extension_sdk::prelude::*;
use specforge_ops::analysis::analyze::AnalyzeOptions;
use specforge_ops::analysis::check::CheckOptions;
use specforge_project::CompiledProject;
use specforge_test_macros::test as specforge_test;
use specforge_wasm::testing::InProcessRuntime;

/// The fake's rule `I901` on a term with no edge at all, as diagnostics name it.
const UNLINKED_TERM: &str = "test.glossary/I901";
/// The fake's rule `I902` on a persona nothing references, as diagnostics name it.
const UNREFERENCED_PERSONA: &str = "test.glossary/I902";

/// A declarative rule `code` of `check` over `kind`, at Info, catalogued as the fake's own.
fn info_rule(
    c: &mut ContributionsBuilder,
    code: &str,
    check: CheckKind,
    kind: &str,
    message: &str,
) {
    c.code(code, |d| {
        d.title(message).explanation(message);
    });
    c.rule(code, |r| {
        r.check(check)
            .target_kind(kind)
            .severity(ValidationSeverity::Info)
            .message_template(message);
    });
}

/// `@test/glossary` 1.0.0, served in process: terms, modules, personas, channels, journeys, features and an open
/// `type` kind, with a reference, a reference list and a string list of each shape the texts write.
fn glossary() -> InProcessRuntime {
    InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@test/glossary", "1.0.0"));
        let string = |k: &mut KindBuilder, name: &str| {
            k.field(name, |f| {
                f.field_type(FieldType::String);
            });
        };
        c.kind("Term", |k| {
            k.keyword("term");
            string(k, "definition");
            k.field("see_also", |f| {
                f.field_type(FieldType::ReferenceList).target_kind("term");
            });
            k.field("aliases", |f| {
                f.field_type(FieldType::StringList);
            });
            k.field("module", |f| {
                f.field_type(FieldType::Reference).target_kind("module");
            });
        });
        c.kind("Module", |k| {
            k.keyword("module");
        });
        c.kind("Persona", |k| {
            k.keyword("persona");
            string(k, "description");
        });
        c.kind("Channel", |k| {
            k.keyword("channel");
            string(k, "description");
        });
        c.kind("Journey", |k| {
            k.keyword("journey");
            k.field("persona", |f| {
                f.field_type(FieldType::Reference).target_kind("persona");
            });
            k.field("channels", |f| {
                f.field_type(FieldType::ReferenceList)
                    .target_kind("channel");
            });
            k.field("flow", |f| {
                f.field_type(FieldType::StringList);
            });
        });
        c.kind("Feature", |k| {
            k.keyword("feature");
            k.field("status", |f| {
                f.field_type(FieldType::Identifier);
            });
            for name in ["contributors", "refs"] {
                k.field(name, |f| {
                    f.field_type(FieldType::StringList);
                });
            }
        });
        c.kind("Type", |k| {
            k.keyword("type").open_fields(true);
        });
        info_rule(
            &mut c,
            "I901",
            CheckKind::NoEdges,
            "term",
            "term '{id}' has no edges",
        );
        info_rule(
            &mut c,
            "I902",
            CheckKind::NoIncomingEdges,
            "persona",
            "persona '{id}' has no incoming edges",
        );
        c
    })
}

/// A project on [`glossary`], `spec` as its one file under `spec/`.
fn glossary_project(spec: &str) -> (TestProject, CompiledProject) {
    let project = TestProject::new()
        .enabling(&["@test/glossary"])
        .config(|c| c["spec_root"] = "spec".into())
        .file("spec/main.spec", spec)
        .serving(glossary());
    let compiled = project.compile();
    (project, compiled)
}

/// The diagnostics of `specforge check`.
fn diagnostics(compiled: &CompiledProject) -> Vec<Value> {
    check_document(compiled, CheckOptions::default())
}

/// The diagnostics of one code.
fn with_code<'d>(diags: &'d [Value], code: &str) -> Vec<&'d Value> {
    diags.iter().filter(|d| d["code"] == code).collect()
}

/// The exported edges as `(source, label, target)`.
fn edges(compiled: &CompiledProject) -> Vec<(String, String, String)> {
    exported(compiled)["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["source"].as_str().unwrap().to_string(),
                e["label"].as_str().unwrap().to_string(),
                e["target"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn has_edge(edges: &[(String, String, String)], source: &str, label: &str, target: &str) -> bool {
    edges.contains(&(source.into(), label.into(), target.into()))
}

#[specforge_test(requirement = "FEATURE-109")]
fn numbers_on_a_string_list_reference_nothing() {
    let (_p, compiled) = glossary_project(
        "term t1 \"T1\" { definition \"one\" see_also [t2] }\n\
         term t2 \"T2\" { definition \"two\" aliases [1, 2] }\n",
    );
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "E003"), Vec::<&Value>::new(), "{diags:?}");
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_bare_word_on_a_string_list_references_nothing() {
    let (_p, compiled) = glossary_project(
        "term t1 \"T1\" { definition \"one\" see_also [t4] }\n\
         term t4 \"T4\" { definition \"four\" aliases alpha }\n",
    );
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "E003"), Vec::<&Value>::new(), "{diags:?}");

    let (_p, compiled) = glossary_project(
        "term t1 \"T1\" { definition \"one\" }\n\
         term t2 \"T2\" { definition \"two\" aliases [t1] }\n",
    );
    assert!(
        !has_edge(&edges(&compiled), "t2", "aliases", "t1"),
        "a string list item is a string, not a reference"
    );
    let diags = diagnostics(&compiled);
    let unlinked: Vec<&str> = with_code(&diags, UNLINKED_TERM)
        .iter()
        .map(|d| d["message"].as_str().unwrap())
        .collect();
    assert_eq!(
        unlinked,
        ["term 't1' has no edges", "term 't2' has no edges"],
        "neither term links the other: {diags:?}"
    );
}

#[specforge_test(requirement = "FEATURE-109")]
fn booleans_and_bare_words_on_a_string_list_reference_nothing() {
    let (_p, compiled) = glossary_project(
        "feature f1 \"F1\" { status proposed contributors [alice, bob] }\n\
         term t1 \"T1\" { definition \"one\" aliases [true, false] }\n",
    );
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "E003"), Vec::<&Value>::new(), "{diags:?}");
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_quoted_id_on_a_reference_list_links() {
    let (_p, compiled) = glossary_project(
        "term t1 \"T1\" { definition \"one\" }\n\
         term t5 \"T5\" { definition \"five\" see_also \"t1\" }\n",
    );
    assert!(has_edge(&edges(&compiled), "t5", "see_also", "t1"));
    let diags = diagnostics(&compiled);
    assert!(
        !with_code(&diags, UNLINKED_TERM)
            .iter()
            .any(|d| d["message"].as_str().unwrap().contains("'t1'")),
        "t1 is referenced: {diags:?}"
    );
}

#[specforge_test(requirement = "FEATURE-109")]
fn quoted_unknown_ids_on_a_reference_list_are_e003() {
    let (_p, compiled) = glossary_project(
        "persona dev \"Dev\" { description \"d\" }\n\
         journey j3 \"J3\" { persona dev channels [\"web\",\"cli\"] flow \"f\" }\n",
    );
    let diags = diagnostics(&compiled);
    let e003 = with_code(&diags, "E003");
    assert_eq!(e003.len(), 2, "{diags:?}");
    for (d, name) in e003.iter().zip(["web", "cli"]) {
        assert!(d["message"].as_str().unwrap().contains(name), "{d}");
        assert_eq!(d["span"]["start_line"], 2, "{d}");
    }
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_mixed_list_on_a_string_list_is_no_error() {
    let (_p, compiled) =
        glossary_project("term t1 \"T1\" { definition \"one\" aliases [\"a\", b] }\n");
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "E001"), Vec::<&Value>::new(), "{diags:?}");
    assert_eq!(with_code(&diags, "E061"), Vec::<&Value>::new(), "{diags:?}");
    let export = exported(&compiled);
    let node = export["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == "t1")
        .unwrap();
    assert_eq!(node["fields"]["aliases"], serde_json::json!(["a", "b"]));
}

#[specforge_test(requirement = "FEATURE-109")]
fn an_open_kinds_undeclared_list_references_nothing() {
    let (_p, compiled) = glossary_project(
        "type Level \"Level\" { levels [critical, high] }\n\
         type Severity \"Severity\" { values [critical, high] }\n",
    );
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "E003"), Vec::<&Value>::new(), "{diags:?}");
}

#[specforge_test(requirement = "FEATURE-109")]
fn an_unresolved_single_reference_is_e003() {
    for spec in [
        "channel cli \"CLI\" { description \"c\" }\n\
         journey j1 \"J1\" { persona ghost_persona channels [cli] flow \"f\" }\n",
        "term t1 \"T1\" { definition \"one\" module ghost_mod }\n",
    ] {
        let (_p, compiled) = glossary_project(spec);
        let diags = diagnostics(&compiled);
        let e003 = with_code(&diags, "E003");
        assert_eq!(e003.len(), 1, "{diags:?}");
        let name = if spec.contains("ghost_persona") {
            "ghost_persona"
        } else {
            "ghost_mod"
        };
        assert!(e003[0]["message"].as_str().unwrap().contains(name));
        let field = if name == "ghost_persona" {
            "persona"
        } else {
            "module"
        };
        assert_eq!(e003[0]["data"]["field"], field, "{}", e003[0]);
    }
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_quoted_single_reference_links() {
    let (_p, compiled) = glossary_project(
        "persona dev \"Dev\" { description \"d\" }\n\
         channel cli \"CLI\" { description \"c\" }\n\
         journey j1 \"J1\" { persona \"dev\" channels [cli] flow \"f\" }\n",
    );
    assert!(has_edge(&edges(&compiled), "j1", "persona", "dev"));
    let diags = diagnostics(&compiled);
    assert!(
        !with_code(&diags, UNREFERENCED_PERSONA)
            .iter()
            .any(|d| d["message"].as_str().unwrap().contains("'dev'")),
        "dev is referenced: {diags:?}"
    );
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_single_reference_to_the_wrong_kind_is_e022() {
    let (_p, compiled) = glossary_project(
        "channel cli \"CLI\" { description \"c\" }\n\
         term glossary_term \"G\" { definition \"g\" }\n\
         journey j1 \"J1\" { persona glossary_term channels [cli] flow \"f\" }\n",
    );
    let diags = diagnostics(&compiled);
    let e022 = with_code(&diags, "E022");
    assert_eq!(e022.len(), 1, "{diags:?}");
    let message = e022[0]["message"].as_str().unwrap();
    for word in ["glossary_term", "persona", "term"] {
        assert!(message.contains(word), "{message}");
    }
}

#[specforge_test(requirement = "FEATURE-124")]
fn a_single_contract_reference_is_a_contract_obligation() {
    // `@test/vocabulary` declares `invariant` a contract target and `failure_mode.invariant` a single reference.
    let compiled = crate::vocabulary::compile(&[(
        "main.spec",
        "invariant inv_one \"Inv\" { guarantee \"holds\" }\n\
         failure_mode fm_one \"FM\" { severity low cause \"c\" effect \"e\" invariant inv_one }\n\
         failure_mode fm_two \"FM2\" { severity low cause \"c\" effect \"e\" }\n",
    )]);
    let doc = analyzed(
        &compiled.project,
        &AnalyzeOptions {
            pass: "contracts".into(),
            ..Default::default()
        },
    );
    let findings = doc["passes"][0]["findings"].as_array().unwrap();
    // The failure mode without the reference is unconstrained: the pass reads the field.
    let unconstrained: Vec<&str> = findings
        .iter()
        .filter(|f| f["code"] == "A010")
        .map(|f| f["message"].as_str().unwrap())
        .collect();
    assert_eq!(
        unconstrained,
        ["failure_mode 'fm_two' declares no contract obligations"],
        "{doc}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f["code"] == "A010" && f["message"].as_str().unwrap().contains("fm_one")),
        "{doc}"
    );
}

// -- Behaviors that were already right, pinned live ------------------------------------------------------

#[test]
fn a_scheme_ref_id_on_a_string_list_links_its_ref() {
    let (_p, compiled) = glossary_project(
        "ref gh.issue:42 \"Issue\"\n\
         feature f1 \"F1\" { status proposed refs [gh.issue:42] }\n",
    );
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "E003"), Vec::<&Value>::new(), "{diags:?}");
    assert_eq!(with_code(&diags, "W012"), Vec::<&Value>::new(), "{diags:?}");
    assert!(has_edge(&edges(&compiled), "f1", "refs", "gh.issue:42"));
}

#[specforge_test(requirement = "FEATURE-109")]
fn an_undeclared_fields_list_links_nothing() {
    let (_p, compiled) = glossary_project(
        "term t1 \"T1\" { definition \"one\" foo [t2] }\n\
         term t2 \"T2\" { definition \"two\" }\n",
    );
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "W020").len(), 1, "{diags:?}");
    assert!(!has_edge(&edges(&compiled), "t1", "foo", "t2"));
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_ref_named_only_by_an_undeclared_field_is_unreferenced() {
    let (_p, compiled) = glossary_project(
        "ref gh.issue:42 \"Issue\"\n\
         term t1 \"T1\" { definition \"one\" refs [gh.issue:42] }\n",
    );
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "W020").len(), 1, "{diags:?}");
    assert_eq!(with_code(&diags, "W012").len(), 1, "{diags:?}");
    let edges = edges(&compiled);
    assert!(
        !edges.iter().any(|(_, _, target)| target == "gh.issue:42"),
        "{edges:?}"
    );
}

#[specforge_test(requirement = "FEATURE-109")]
fn the_other_side_of_a_relation_links_nothing() {
    let (_p, compiled) = glossary_project(
        "module m1 \"M1\" { terms [t1] }\n\
         term t1 \"T1\" { definition \"one\" }\n",
    );
    let diags = diagnostics(&compiled);
    assert_eq!(with_code(&diags, "E079").len(), 1, "{diags:?}");
    let edges = edges(&compiled);
    assert!(
        !edges.iter().any(|(source, _, _)| source == "m1"),
        "{edges:?}"
    );
}

#[specforge_test(requirement = "FEATURE-109")]
fn a_wrong_kind_reference_is_e022_at_the_reference_with_help() {
    let (_p, compiled) = glossary_project(
        "channel cli \"CLI\" { description \"c\" }\n\
         term glossary_term \"G\" { definition \"g\" }\n\
         journey j1 \"J1\" { persona glossary_term channels [cli] flow \"f\" }\n",
    );
    let diags = diagnostics(&compiled);
    let e022 = with_code(&diags, "E022");
    assert_eq!(e022.len(), 1, "{diags:?}");
    let span = &e022[0]["span"];
    let line = "journey j1 \"J1\" { persona ";
    assert_eq!(span["start_line"], 3, "{span}");
    assert_eq!(span["start_col"], line.len() + 1, "{span}");
    assert_eq!(
        e022[0]["suggestion"], "name a persona here, or drop the reference",
        "{span}"
    );
}
