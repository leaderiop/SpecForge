//! The vocabulary the navigation and typed-edit tests write their texts in, declared here as the in-process
//! extension `@test/vocabulary`: each kind, field and verify kind is one a text of these tests uses.

use crate::navigate::Compiled;
use specforge_extension_sdk::prelude::*;
use specforge_project::SharedRuntime;
use specforge_project::testing::TestProject;
use specforge_wasm::testing::InProcessRuntime;
use std::path::Path;
use std::sync::Arc;

/// The `extensions` entry that loads [`vocabulary`].
pub const VOCABULARY: &[&str] = &["@test/vocabulary"];

const DIRECTION: Vocabulary = Vocabulary::new(&["inbound", "outbound", "bidirectional"]);
const SEVERITY: Vocabulary = Vocabulary::new(&["low", "medium", "high"]);
const STATUS: Vocabulary = Vocabulary::new(&["proposed", "accepted"]);

/// `@test/vocabulary` 1.0.0, served in process: invariants, behaviors, events, types, ports, failure modes, decisions,
/// processes, features and milestones.
pub fn vocabulary() -> InProcessRuntime {
    InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@test/vocabulary", "1.0.0"));
        c.kind("Invariant", |k| {
            k.keyword("invariant").contract_target();
            k.field("guarantee", |f| {
                f.field_type(FieldType::String).required().normative();
            });
            k.field("expression", |f| {
                f.field_type(FieldType::String).normative();
            });
            k.field("risk", |f| {
                f.vocabulary(&SEVERITY);
            });
        });
        c.kind("Behavior", |k| {
            k.keyword("behavior")
                .description("One operation's contract.")
                .supports_verify(true)
                .verify_kinds(&["unit", "integration"]);
            k.field("contract", |f| {
                f.field_type(FieldType::String)
                    .required()
                    .normative()
                    .headline();
            });
            k.field("invariants", |f| {
                f.field_type(FieldType::ReferenceList)
                    .target_kind("invariant")
                    .inverse_of("enforced_by");
            });
            k.field("types", |f| {
                f.field_type(FieldType::ReferenceList).target_kind("type");
            });
            k.field("produces", |f| {
                f.field_type(FieldType::ReferenceList).target_kind("event");
            });
            k.field("consumes", |f| {
                f.field_type(FieldType::ReferenceList).target_kind("event");
            });
            k.field("depends_on", |f| {
                f.field_type(FieldType::ReferenceList)
                    .target_kind("behavior");
            });
            k.field("category", |f| {
                f.field_type(FieldType::Identifier);
            });
            k.field("refs", |f| {
                f.field_type(FieldType::StringList);
            });
            k.field("requires", |f| {
                f.field_type(FieldType::Block);
            });
            k.field("ensures", |f| {
                f.field_type(FieldType::Block);
            });
            k.field("ports", |f| {
                f.field_type(FieldType::ReferenceList).target_kind("port");
            });
            k.field("abstract", |f| {
                f.field_type(FieldType::Bool);
            });
            k.field("features", |f| {
                f.field_type(FieldType::ReferenceList)
                    .target_kind("feature");
            });
        });
        c.kind("Event", |k| {
            k.keyword("event");
            k.field("payload", |f| {
                f.field_type(FieldType::Reference).target_kind("type");
            });
            k.field("category", |f| {
                f.field_type(FieldType::Identifier);
            });
            k.field("refs", |f| {
                f.field_type(FieldType::StringList);
            });
            k.field("contract", |f| {
                f.field_type(FieldType::String);
            });
        });
        c.kind("Type", |k| {
            k.keyword("type")
                .has_body_parser()
                .open_fields(true)
                .declares_types();
            k.field("composed_types", |f| {
                f.field_type(FieldType::ReferenceList)
                    .target_kind("type")
                    .derived_from("type_expressions");
            });
            k.field("refs", |f| {
                f.field_type(FieldType::StringList);
            });
        });
        c.kind("Port", |k| {
            k.keyword("port").has_body_parser().open_fields(true);
            k.field("direction", |f| {
                f.vocabulary(&DIRECTION).required();
            });
            k.field("methods", |f| {
                f.field_type(FieldType::Block);
            });
            k.field("types", |f| {
                f.field_type(FieldType::ReferenceList)
                    .target_kind("type")
                    .derived_from("method_signatures");
            });
        });
        c.kind("FailureMode", |k| {
            k.keyword("failure_mode");
            k.field("severity", |f| {
                f.vocabulary(&SEVERITY).required();
            });
            k.field("cause", |f| {
                f.field_type(FieldType::String).required();
            });
            k.field("effect", |f| {
                f.field_type(FieldType::String).required();
            });
            k.field("rpn", |f| {
                f.field_type(FieldType::Integer);
            });
            k.field("post_mitigation", |f| {
                f.field_type(FieldType::Block);
            });
            k.field("invariant", |f| {
                f.field_type(FieldType::Reference).target_kind("invariant");
            });
        });
        c.kind("Decision", |k| {
            k.keyword("decision");
            k.field("status", |f| {
                f.vocabulary(&STATUS).required();
            });
            k.field("context", |f| {
                f.field_type(FieldType::String).required();
            });
            k.field("decision", |f| {
                f.field_type(FieldType::String).required();
            });
            k.field("consequences", |f| {
                f.field_type(FieldType::StringList);
            });
        });
        c.kind("Feature", |k| {
            k.keyword("feature");
            k.field("problem", |f| {
                f.field_type(FieldType::String);
            });
        });
        c.kind("Milestone", |k| {
            k.keyword("milestone");
            k.field("status", |f| {
                f.field_type(FieldType::Identifier);
            });
            k.field("features", |f| {
                f.field_type(FieldType::ReferenceList)
                    .target_kind("feature");
            });
        });
        c.kind("Process", |k| {
            k.keyword("process");
            k.field("alphabet", |f| {
                f.field_type(FieldType::StringList).required();
            });
            k.field("initial_state", |f| {
                f.field_type(FieldType::Identifier).required();
            });
        });
        c
    })
}

/// The `extensions` entry that loads [`testing`]: the vocabulary and the enhancement making its ports, types and
/// failure modes testable.
pub const TESTING: &[&str] = &["@test/vocabulary", "@test/testing"];

/// [`vocabulary`] with `@test/testing` 1.0.0 beside it, which enhances `port` (verify kinds `integration`, `unit`),
/// `type` and `failure_mode` (verify kind `unit`) so they are testable.
pub fn testing() -> InProcessRuntime {
    vocabulary().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@test/testing", "1.0.0"));
        c.enhance("port", |e| {
            e.verify_kinds(&["integration", "unit"]);
        });
        c.enhance("type", |e| {
            e.verify_kinds(&["unit"]);
        });
        c.enhance("failure_mode", |e| {
            e.verify_kinds(&["unit"]);
        });
        c
    })
}

/// A project of `files` enabling `extensions`, compiled on `runtime` alone (it serves every extension enabled).
pub fn compile_on(
    runtime: InProcessRuntime,
    extensions: &[&str],
    files: &[(&str, &str)],
) -> Compiled {
    let test = TestProject::new()
        .enabling(extensions)
        .files(files)
        .serving(runtime);
    let project = test.compile();
    let unloaded: Vec<_> = project
        .diagnostics()
        .into_iter()
        .filter(|d| d.code == "I002")
        .collect();
    assert!(
        unloaded.is_empty(),
        "the extensions did not load: {unloaded:?}"
    );
    Compiled {
        _dir: test.into_dir(),
        project,
    }
}

/// [`vocabulary`], installed into the project at `root` (a directory a test lays out itself, its `specforge.json`
/// enabling [`VOCABULARY`]): the runtime to compile or migrate it in.
pub fn served_at(root: &Path) -> SharedRuntime {
    let runtime = vocabulary();
    specforge_installed::testing::install_configured(
        root,
        &specforge_project::builtins(),
        &runtime,
    );
    Arc::new(runtime)
}

/// A project of `files` compiled on [`vocabulary`].
pub fn compile(files: &[(&str, &str)]) -> Compiled {
    compile_on(vocabulary(), VOCABULARY, files)
}

#[test]
fn the_navigation_texts_are_typed_by_the_vocabulary() {
    let p = crate::navigate::nav();
    let graph = p.project.graph();
    assert_eq!(graph.node("session_limit").unwrap().kind.raw, "invariant");
    assert_eq!(graph.node("login").unwrap().kind.raw, "behavior");
    let edges: Vec<(&str, &str)> = graph
        .edges_from("login")
        .iter()
        .map(|e| (e.target.as_str(), e.label.as_str()))
        .collect();
    assert_eq!(edges, [("session_limit", "invariants")]);
    let diagnostics = p.project.diagnostics();
    let unresolved: Vec<&str> = diagnostics
        .iter()
        .filter(|d| d.code == "E003")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        unresolved,
        ["unresolved reference 'sesion_limit' in entity 'logout'"],
        "only the misspelled reference is unresolved"
    );
    // Every kind and field the texts write is declared.
    let untyped: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == "E024" || d.code == "W020")
        .collect();
    assert!(untyped.is_empty(), "{untyped:?}");
}

#[test]
fn the_testing_enhancement_makes_ports_and_types_testable() {
    let c = compile_on(
        testing(),
        TESTING,
        &[(
            "a.spec",
            "port auth_port \"Auth port\" {\n  direction inbound\n  verify unit \"login returns a session\"\n}\n\n\
             type user \"User\" {\n  name string\n  verify unit \"has a name\"\n}\n",
        )],
    );
    let view = specforge_ops::view::ProjectView::of(&c.project);
    let kinds = |kind| specforge_ops::authoring::edit::verify_kinds_of(&view, kind).to_vec();
    assert_eq!(kinds("port"), ["integration", "unit"]);
    assert_eq!(kinds("type"), ["unit"]);
    assert!(kinds("invariant").is_empty());
    let unexpected: Vec<_> = c
        .project
        .diagnostics()
        .into_iter()
        .filter(|d| ["E024", "E003", "I004", "W020"].contains(&d.code.as_str()))
        .collect();
    assert!(unexpected.is_empty(), "{unexpected:?}");
}

#[test]
fn accepts_verify_answers_what_each_kinds_registry_entry_says() {
    // `@test/any-text` makes `decision` accept verify with no verify kind: its list is empty, as is the list of a
    // kind that accepts none, so only `supports_verify` tells the two apart.
    let runtime = testing().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@test/any-text", "1.0.0"));
        c.enhance("decision", |e| {
            e.verify_kinds(&[]);
        });
        c
    });
    let extensions = [TESTING, &["@test/any-text"]].concat();
    let c = compile_on(runtime, &extensions, &[("a.spec", "")]);
    let view = specforge_ops::view::ProjectView::of(&c.project);
    let accepts = |kind| specforge_ops::authoring::edit::accepts_verify(&view, kind);
    assert!(accepts("decision"));
    assert!(specforge_ops::authoring::edit::verify_kinds_of(&view, "decision").is_empty());
    assert!(!accepts("invariant"));
    assert!(specforge_ops::authoring::edit::verify_kinds_of(&view, "invariant").is_empty());
    let mut answers = Vec::new();
    for (name, entry) in view.registries().kinds().iter() {
        assert_eq!(accepts(name), entry.supports_verify, "{name}");
        answers.push(entry.supports_verify);
    }
    // Both answers occur, so the loop above cannot pass on an empty registry.
    assert!(
        answers.contains(&true) && answers.contains(&false),
        "{answers:?}"
    );
    assert!(accepts("port"));
    assert!(!accepts("no_such_kind"));
}

#[test]
fn the_failure_mode_decision_and_process_texts_are_typed_by_the_vocabulary() {
    let c = compile(&[(
        "a.spec",
        "failure_mode slow_disk \"Slow Disk\" {\n  severity high\n  cause    \"Old hardware\"\n  \
         effect   \"Slow reads\"\n  rpn      10\n}\n\n\
         decision d1 \"D\" {\n  status   accepted\n  context  \"c\"\n  decision \"d\"\n}\n\n\
         process p1 \"P\" {\n  alphabet      [\"a\"]\n  initial_state s\n}\n\n\
         port port_one \"P1\" {\n  direction bidirectional\n}\n\n\
         behavior beh \"B\" {\n  ports    [port_one]\n  abstract true\n  contract \"c\"\n  \
         ensures {\n    done \"It is done\"\n  }\n}\n",
    )]);
    let graph = c.project.graph();
    let kinds: Vec<&str> = ["slow_disk", "d1", "p1"]
        .iter()
        .map(|id| graph.node(id).unwrap().kind.raw.as_str())
        .collect();
    assert_eq!(kinds, ["failure_mode", "decision", "process"]);
    let edges: Vec<(&str, &str)> = graph
        .edges_from("beh")
        .iter()
        .map(|e| (e.target.as_str(), e.label.as_str()))
        .collect();
    assert_eq!(edges, [("port_one", "ports")]);
    let unexpected: Vec<_> = c
        .project
        .diagnostics()
        .into_iter()
        .filter(|d| ["E024", "E003", "E006", "W020"].contains(&d.code.as_str()))
        .collect();
    assert!(unexpected.is_empty(), "{unexpected:?}");
}
