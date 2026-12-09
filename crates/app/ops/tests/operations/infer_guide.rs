//! The inference guide (ADR 0015 "Prompt read views"): what an
//! agent is told to look for to infer a project's entities from code.

use serde_json::json;
use specforge_extension_sdk::prelude::*;
use specforge_installed::Installed;
use specforge_ops::read::infer::{InferencePlanRequest, guide, inference_plan, kind_guide};
use specforge_project::Environment;
use specforge_project::testing::{item_declarations, item_node};
use specforge_protocol_types::ExtensionDeclaration;
use specforge_registry::build_registries;
use specforge_test::prelude::*;

use crate::view_support::{Assembled, Viewed, config_read, loaded};

/// A declaration of `name` that declares each of `kinds` (a keyword and an
/// inference guide).
fn extension(name: &str, kinds: &[(&str, Option<&str>)]) -> ExtensionDeclaration {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(name, "1.0.0"));
    for (kind, guide) in kinds {
        c.kind(kind, |k| {
            k.description(&format!("A {kind}"));
            if let Some(guide) = guide {
                k.inference_guide(guide);
            }
        });
    }
    c.declaration()
}

/// The project whose source is `source`, built over `declarations`.
fn project_of(source: &str, declarations: Vec<ExtensionDeclaration>) -> Assembled {
    Assembled::over(build_registries(declarations)).source(source)
}

#[specforge_test(requirement = "FEATURE-053")]
fn a_guide_is_the_extension_s_then_the_project_s() {
    let project = Assembled::assembling(|root| {
        Environment::assemble(
            config_read(
                root,
                json!({"inference": {
                    "global": "This is a Rust project",
                    "kinds": {"behavior": "In our codebase, behaviors are in use_cases/"},
                }}),
            ),
            Installed::unread(root),
            loaded(vec![extension(
                "@t/soft",
                &[("behavior", Some("Look for public functions"))],
            )]),
        )
    })
    .source("");
    let view = project.view();

    let guide = guide(&view);
    assert_eq!(
        guide.kinds[0].guide,
        "Look for public functions\n\n**Project-specific:**\nIn our codebase, behaviors are in use_cases/"
    );
    assert_eq!(guide.conventions, Some("This is a Rust project"));
    assert_eq!(
        kind_guide(&view, "behavior").unwrap().guide,
        guide.kinds[0].guide
    );
}

#[specforge_test(requirement = "FEATURE-053")]
fn a_kind_without_an_extension_guide_has_the_project_s_alone() {
    let project = Assembled::assembling(|root| {
        Environment::assemble(
            config_read(
                root,
                json!({"inference": {"kinds": {"behavior": "Look in use_cases/"}}}),
            ),
            Installed::unread(root),
            loaded(vec![extension(
                "@t/soft",
                &[("behavior", None), ("event", None)],
            )]),
        )
    })
    .source("");
    let view = project.view();

    let guide = guide(&view);
    assert_eq!(guide.kind("behavior").unwrap().guide, "Look in use_cases/");
    assert_eq!(guide.kind("event").unwrap().guide, "");
    assert_eq!(guide.conventions, None);
}

#[specforge_test(requirement = "FEATURE-053")]
fn a_kind_guide_lists_every_registered_field() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@t/soft", "1.0.0"));
    c.kind("behavior", |k| {
        k.field("description", |f| {
            f.field_type(FieldType::String).description("A description");
        });
    });
    // The extension's shared field is registered on the kind too.
    c.shared_field("tags", |f| {
        f.field_type(FieldType::StringList);
    });
    let project = project_of("", vec![c.declaration()]);
    let guide = kind_guide(&project.view(), "behavior").unwrap();

    let fields: Vec<(&str, &str)> = guide
        .fields
        .iter()
        .map(|f| (f.name(), f.field_type().as_str()))
        .collect();
    assert_eq!(fields, [("description", "string"), ("tags", "string_list")]);
    assert_eq!(
        serde_json::to_value(guide.document()).unwrap()["fields"][0]["description"],
        "A description"
    );
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_example_writes_each_field_by_its_type() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@t/soft", "1.0.0"));
    c.kind("widget", |k| {
        k.field("owner", |f| {
            f.field_type(FieldType::Reference)
                .target_kind("widget")
                .required();
        });
        k.field("steps", |f| {
            f.field_type(FieldType::StringList).required();
        });
        k.field("active", |f| {
            f.field_type(FieldType::Bool);
        });
        k.field("count", |f| {
            f.field_type(FieldType::Integer);
        });
        k.field("methods", |f| {
            f.field_type(FieldType::Block);
        });
        k.field("refs_to", |f| {
            f.field_type(FieldType::ReferenceList).target_kind("widget");
        });
    });
    let project = project_of("", vec![c.declaration()]);
    let example = kind_guide(&project.view(), "widget").unwrap().example();

    // Required fields first (in name order), then the first three optional
    // ones by name: active, count, methods; refs_to is the fourth.
    assert_eq!(
        example,
        "widget example_widget \"Example Title\" {\n  owner ref_id\n  steps [\"item1\", \"item2\"]\n  active true\n  count 0\n  methods {\n  }\n}"
    );

    // And the remaining types.
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@t/soft", "1.0.0"));
    c.kind("gadget", |k| {
        k.field("level", |f| {
            f.vocabulary(&Vocabulary::new(&["low", "high"]));
        });
        k.field("note", |f| {
            f.field_type(FieldType::String);
        });
        k.field("refs_to", |f| {
            f.field_type(FieldType::ReferenceList).target_kind("gadget");
        });
        k.field("due", |f| {
            f.field_type(FieldType::Date);
        });
    });
    let project = project_of("", vec![c.declaration()]);
    assert_eq!(
        kind_guide(&project.view(), "gadget").unwrap().example(),
        "gadget example_gadget \"Example Title\" {\n  due 2026-01-01\n  level low\n  note \"...\"\n}"
    );
}

#[specforge_test(requirement = "FEATURE-053")]
fn a_kind_declared_twice_is_guided_by_the_first() {
    let project = project_of(
        "",
        vec![
            extension("@t/first", &[("behavior", Some("first"))]),
            extension("@t/second", &[("behavior", Some("second"))]),
        ],
    );
    let view = project.view();

    let kind = kind_guide(&view, "behavior").unwrap();
    assert_eq!(kind.guide, "first");
    assert_eq!(kind.extension, "@t/first");
    let guide = guide(&view);
    assert_eq!(guide.kinds.len(), 1);
    assert_eq!(guide.kinds[0].extension, "@t/first");
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_spec_directory_is_the_spec_root_relative_to_the_root() {
    let rooted = |config: serde_json::Value| {
        Assembled::assembling(|root| {
            Environment::assemble(
                config_read(root, config),
                Installed::unread(root),
                loaded(Vec::new()),
            )
        })
        .source("")
    };
    let project = rooted(json!({"spec_root": "model"}));
    assert_eq!(guide(&project.view()).spec_directory, "model/");
    let project = rooted(json!({"spec_root": "docs/spec"}));
    assert_eq!(guide(&project.view()).spec_directory, "docs/spec/");
    let project = rooted(json!({}));
    assert_eq!(guide(&project.view()).spec_directory, "./");

    // A view without a root has no relative directory.
    let project = rooted(json!({"spec_root": "model"}));
    let rootless = project.rootless_view();
    assert_eq!(guide(&rootless).spec_directory, "./");
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_guide_lists_extensions_kinds_and_entities() {
    let project = project_of(
        "behavior zeta \"Z\" {\n}\nbehavior alpha \"A\" {\n}\nwidget w \"W\" {\n}\n",
        vec![
            extension("@t/soft", &[("behavior", None), ("event", None)]),
            extension("@t/more", &[("type", None)]),
        ],
    );
    let view = project.view();
    let guide = guide(&view);

    assert_eq!(guide.extensions, ["@t/soft", "@t/more"]);
    let kinds: Vec<&str> = guide.kinds.iter().map(|k| k.keyword).collect();
    assert_eq!(kinds, ["behavior", "event", "type"]);
    // `widget` is no declared kind (E024's), and still counted.
    assert_eq!(
        guide.entities_by_kind.into_iter().collect::<Vec<_>>(),
        [("behavior", 2), ("widget", 1)]
    );
    assert_eq!(guide.kinds[0].existing, ["alpha", "zeta"]);
    let json = serde_json::to_value(kind_guide(&view, "behavior").unwrap().document()).unwrap();
    assert_eq!(json["existing_entity_ids"], json!(["alpha", "zeta"]));
}

/// A collector's kind is no kind to infer, and the overview says so with why, as it does for every kind it leaves out
/// (ADR 0397 D9).
#[specforge_test(requirement = "FEATURE-053")]
fn a_collected_kind_is_not_a_kind_to_infer() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@t/code", "1.0.0"));
    c.kind("package", |k| {
        k.collected(&["pkg"]);
    });
    let project = project_of(
        "",
        vec![extension("@t/soft", &[("behavior", None)]), c.declaration()],
    );
    let document = serde_json::to_value(guide(&project.view()).document()).unwrap();

    let kinds: Vec<&str> = document["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|kind| kind["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["behavior"], "{document}");
    assert_eq!(
        document["not_inferred"],
        json!([{"kind": "package", "extension": "@t/code", "why": FACTS}])
    );
}

#[specforge_test(requirement = "FEATURE-053")]
fn a_guide_field_lists_an_enums_values_and_its_default() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@t/soft", "1.0.0"));
    c.kind("gadget", |k| {
        k.field("level", |f| {
            f.vocabulary(&Vocabulary::new(&["low", "high"]).absent_as("high"));
        });
        k.field("note", |f| {
            f.field_type(FieldType::String);
        });
    });
    let project = project_of("", vec![c.declaration()]);
    let guide = kind_guide(&project.view(), "gadget").unwrap();

    let document = serde_json::to_value(guide.document()).unwrap();
    let fields = document["fields"].as_array().unwrap();
    let field = |name: &str| fields.iter().find(|f| f["name"] == name).unwrap();
    assert_eq!(field("level")["values"], json!(["low", "high"]));
    assert_eq!(field("level")["default"], json!("high"));
    assert!(field("note").get("values").is_none());
    assert!(field("note").get("default").is_none());
    assert!(
        guide.example().contains("level high"),
        "{}",
        guide.example()
    );
}

#[specforge_test(requirement = "FEATURE-025")]
#[specforge_test(requirement = "FEATURE-064")]
#[specforge_test(requirement = "FEATURE-130")]
fn kind_guide_refuses_an_undeclared_kind() {
    let project = project_of("", vec![extension("@t/soft", &[("behavior", None)])]);
    let error = kind_guide(&project.view(), "behaviour").unwrap_err();
    assert_eq!(error.error.code, "unknown_kind");
    assert_eq!(
        error.error.suggestion.as_deref(),
        Some("did you mean 'behavior'?")
    );
}

/// A declaration of `name`: each of `kinds` (a keyword) with reference-list
/// fields to the kinds in its entry.
fn linked(name: &str, kinds: &[(&str, &[&str])]) -> ExtensionDeclaration {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(name, "1.0.0"));
    for (kind, targets) in kinds {
        c.kind(kind, |k| {
            for target in *targets {
                k.field(&format!("{target}s"), |f| {
                    f.field_type(FieldType::ReferenceList).target_kind(target);
                });
            }
        });
    }
    c.declaration()
}

fn plan_kinds(project: &Assembled) -> Vec<String> {
    inference_plan(&project.view(), &InferencePlanRequest::default())
        .unwrap()
        .kind_priorities
        .into_iter()
        .map(|priority| priority.kind)
        .collect()
}

#[specforge_test(requirement = "FEATURE-053")]
fn kinds_are_ordered_by_what_they_reference() {
    // behavior -> event, type; event -> type; one behavior is written.
    let project = project_of(
        "behavior b \"B\" {\n}\n",
        vec![linked(
            "@t/soft",
            &[
                ("behavior", &["event", "type"]),
                ("event", &["type"]),
                ("type", &[]),
                ("feature", &[]),
            ],
        )],
    );
    assert_eq!(
        plan_kinds(&project),
        ["type", "event", "feature", "behavior"]
    );

    // A kind referencing itself waits for nothing; the cycle a -> b -> a
    // falls back to declaration order.
    let cycle = project_of(
        "",
        vec![linked(
            "@t/soft",
            &[("a", &["b"]), ("b", &["a"]), ("c", &["c"])],
        )],
    );
    assert_eq!(plan_kinds(&cycle), ["c", "a", "b"]);
}

/// A project whose graph holds one item fact in each of the sources `files` under `src/`, and `manifest` as
/// `specforge-infer.json` when given.
fn sources(files: &[String], manifest: Option<serde_json::Value>) -> Assembled {
    let mut project = project_of("", item_declarations());
    for (n, file) in files.iter().enumerate() {
        project
            .graph_mut()
            .add_node(item_node(&format!("rust:p::stub{n}"), file, 1));
    }
    std::fs::create_dir_all(project.root().join("src")).unwrap();
    for file in files {
        std::fs::write(project.root().join(file), "fn stub() {}\n").unwrap();
    }
    if let Some(manifest) = manifest {
        std::fs::write(
            project.root().join("specforge-infer.json"),
            manifest.to_string(),
        )
        .unwrap();
    }
    project
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_plan_excludes_analyzed_files() {
    let project = sources(
        &["src/a.rs".to_string(), "src/b.rs".to_string()],
        Some(json!({
            "version": 1,
            "source_roots": ["src"],
            "source_index": [{
                "path": "src/a.rs",
                "content_hash": "h",
                "entities_produced": ["e"],
                "analyzed_at": "2026-10-01T00:00:00Z",
            }],
        })),
    );
    let plan = inference_plan(&project.view(), &InferencePlanRequest::default()).unwrap();
    assert_eq!(plan.unanalyzed.files, ["src/b.rs"]);
    assert_eq!(plan.progress.summary.files_analyzed, 1);
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_plan_targets_the_spec_root_unless_told() {
    let project = Assembled::assembling(|root| {
        Environment::assemble(
            config_read(root, json!({"spec_root": "model"})),
            Installed::unread(root),
            loaded(Vec::new()),
        )
    })
    .source("");

    let default = inference_plan(&project.view(), &InferencePlanRequest::default()).unwrap();
    assert_eq!(default.target_spec_directory, "model/");
    let told = inference_plan(
        &project.view(),
        &InferencePlanRequest {
            target_spec_directory: Some("specs/"),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(told.target_spec_directory, "specs/");
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_plan_pages_its_file_lists() {
    let files: Vec<String> = (0..60).map(|i| format!("src/mod_{i:02}.rs")).collect();
    let project = sources(&files, None);

    let first = inference_plan(&project.view(), &InferencePlanRequest::default()).unwrap();
    assert_eq!(first.unanalyzed.files.len(), 50);
    assert_eq!(
        (first.unanalyzed.total, first.unanalyzed.remaining),
        (60, 10)
    );
    assert_eq!(first.next_cursor, Some(50));

    let second = inference_plan(
        &project.view(),
        &InferencePlanRequest {
            cursor: 50,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(second.unanalyzed.files.len(), 10);
    assert_eq!(second.unanalyzed.files[0], "src/mod_50.rs");
    assert_eq!(second.next_cursor, None);
}

#[specforge_test(requirement = "INVARIANT-067")]
fn an_unknown_kind_guide_is_about_its_kind() {
    use specforge_ops::read::infer::KindGuideField;
    let project = project_of("", vec![extension("@t/soft", &[("behavior", None)])]);
    let refusal = kind_guide(&project.view(), "behaviour").unwrap_err();
    assert_eq!(refusal.subject, Some(KindGuideField::Kind));
}

/// `@t/work` declaring `widget`, a kind an agent infers, `ledger`, which only a person writes (ADR 0289), `journal`, a
/// record of the work no agent infers (ADR 0397 D8), `seal`, a person's record, which reads as the record (the
/// declaration first), and `gauge`, facts a collector writes (ADR 0327); one journal entity is written.
fn widget_ledger_and_journal() -> Assembled {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@t/work", "1.0.0"));
    c.kind("widget", |k| {
        k.description("A widget");
    });
    c.kind("ledger", |k| {
        k.description("A ledger").human();
    });
    c.kind("journal", |k| {
        k.description("A journal").never_inferred();
    });
    c.kind("seal", |k| {
        k.description("A seal").human().never_inferred();
    });
    c.kind("gauge", |k| {
        k.description("A gauge").collected(&["g"]);
    });
    project_of("journal j \"J\" {\n}\n", vec![c.declaration()])
}

/// Why the guide says no agent infers a record of the work, and a collector's facts.
const RECORD: &str = "records of the work, written by their extension's commands";
const FACTS: &str = "facts a collector writes with `specforge collect`, never a spec file";

#[specforge_test(requirement = "FEATURE-053")]
fn the_guide_lists_only_the_kinds_an_agent_infers() {
    let project = widget_ledger_and_journal();
    let document = serde_json::to_value(guide(&project.view()).document()).unwrap();

    let kinds: Vec<&str> = document["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|kind| kind["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["widget"], "{document}");
    assert_eq!(
        document["not_inferred"],
        json!([
            {"kind": "ledger", "extension": "@t/work", "why": "only a person writes them"},
            {"kind": "journal", "extension": "@t/work", "why": RECORD},
            {"kind": "seal", "extension": "@t/work", "why": RECORD},
            {"kind": "gauge", "extension": "@t/work", "why": FACTS},
        ])
    );
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_kind_guide_of_a_record_says_agents_do_not_infer_it() {
    let project = widget_ledger_and_journal();
    let view = project.view();

    let journal = serde_json::to_value(kind_guide(&view, "journal").unwrap().document()).unwrap();
    assert_eq!(journal["not_inferred"], RECORD);
    assert_eq!(journal["existing_entity_ids"], json!(["j"]));
    // A person's kind that also declares `never_inferred` reads as the record; a collector's kind says so.
    let why = |kind: &str| {
        serde_json::to_value(kind_guide(&view, kind).unwrap().document()).unwrap()["not_inferred"]
            .clone()
    };
    assert_eq!(why("seal"), RECORD);
    assert_eq!(why("gauge"), FACTS);
    let widget = serde_json::to_value(kind_guide(&view, "widget").unwrap().document()).unwrap();
    assert!(widget.get("not_inferred").is_none(), "{widget}");
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_plan_leaves_out_the_kinds_no_agent_infers() {
    assert_eq!(plan_kinds(&widget_ledger_and_journal()), ["widget"]);
}
