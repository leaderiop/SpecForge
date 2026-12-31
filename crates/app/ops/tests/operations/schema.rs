//! The schema operation (`specforge schema`, `specforge.schema`): the
//! document it answers and the JSON Schema it publishes. Moved from the
//! emitter's serve-schema tests when the CLI began printing the
//! operation's outcome (ADR 0027's round, ADR 0015 D8).

use serde_json::{Value, json};
use specforge_emitter::GraphProtocolSchema;
use specforge_ops::read::export::Format;
use specforge_ops::read::schema::{SchemaRequest, json_schema, schema};
use specforge_protocol_types::{
    EdgeTypeDescriptor, EntityKindDescriptor, ExtensionDeclaration, FieldDescriptor,
    HandshakeResponse, ValidationRuleDescriptor,
};
use specforge_registry::build_registries;
use specforge_test_macros::test as specforge_test;

use crate::view_support::{Assembled, Viewed, plain, schema_json};

/// A project whose one extension, `@t/soft` 1.0.0, declares `behavior`
/// (testable, a `contract` and a `features` reference), `feature` and
/// `event`; `implements` runs behavior → feature, `emits` feature →
/// event; one validation rule targets behavior.
fn project() -> Assembled {
    let field = |name: &str, field_type: &str| FieldDescriptor {
        name: name.into(),
        field_type: field_type.into(),
        ..FieldDescriptor::default()
    };
    let edge = |label: &str, source: &str, target: &str| EdgeTypeDescriptor {
        label: label.into(),
        source_kind: Some(source.into()),
        target_kind: Some(target.into()),
        ..EdgeTypeDescriptor::default()
    };
    let declaration = ExtensionDeclaration {
        handshake: HandshakeResponse {
            name: "@t/soft".into(),
            version: "1.0.0".into(),
            ..HandshakeResponse::default()
        },
        entities: vec![
            EntityKindDescriptor {
                name: "behavior".into(),
                testable: true,
                supports_verify: true,
                fields: vec![
                    field("contract", "string"),
                    FieldDescriptor {
                        edge: Some("implements".into()),
                        target_kind: Some("feature".into()),
                        ..field("features", "reference_list")
                    },
                ],
                ..EntityKindDescriptor::default()
            },
            EntityKindDescriptor {
                name: "feature".into(),
                ..EntityKindDescriptor::default()
            },
            EntityKindDescriptor {
                name: "event".into(),
                ..EntityKindDescriptor::default()
            },
        ],
        edges: vec![
            edge("implements", "behavior", "feature"),
            edge("emits", "feature", "event"),
        ],
        validation_rules: vec![ValidationRuleDescriptor {
            code: "W901".into(),
            message_template: "{id} has no contract".into(),
            check: "field_required".into(),
            target_kind: Some("behavior".into()),
            field: Some("contract".into()),
            ..ValidationRuleDescriptor::default()
        }],
        ..ExtensionDeclaration::default()
    };
    Assembled::over(build_registries(vec![declaration])).source("")
}

/// The labels of a document's edge types.
fn labels(document: &Value) -> Vec<&str> {
    let mut labels: Vec<&str> = document["edge_types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| edge["label"].as_str().unwrap())
        .collect();
    labels.sort_unstable();
    labels
}

#[specforge_test(requirement = "FEATURE-120")]
fn the_outcome_serializes_the_whole_schema() {
    let project = project();
    let outcome = plain(schema(&project.view(), &SchemaRequest::default()).unwrap());
    let text = serde_json::to_string_pretty(&outcome).unwrap();
    let parsed: Value = serde_json::from_str(&text).unwrap();

    assert_eq!(
        parsed["extensions"],
        json!([{ "name": "@t/soft", "version": "1.0.0" }])
    );
    let mut kinds: Vec<&str> = parsed["entity_kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["name"].as_str().unwrap())
        .collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["behavior", "event", "feature"]);
    let behavior = parsed["entity_kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["name"] == "behavior")
        .unwrap();
    assert_eq!(behavior["source_extension"], "@t/soft");
    assert_eq!(behavior["testable"], true);
    assert!(
        behavior["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["name"] == "contract" && f["field_type"] == "string"),
        "{behavior}"
    );
    assert_eq!(labels(&parsed), ["emits", "implements"]);
    assert!(parsed.get("validation_rules").is_none(), "not asked for");

    // Nothing is lost: it reads back as the schema, and is the schema's own
    // serialization, keys in order.
    let back: GraphProtocolSchema = serde_json::from_str(&text).unwrap();
    assert_eq!(back.entity_kinds, outcome.entity_kinds);
    assert_eq!(text, serde_json::to_string_pretty(&outcome).unwrap());
}

#[specforge_test(requirement = "FEATURE-120")]
fn a_kind_keeps_its_entry_and_the_edges_that_touch_it() {
    let project = project();
    for (kind, edges) in [
        ("behavior", vec!["implements"]),
        ("feature", vec!["emits", "implements"]),
        ("event", vec!["emits"]),
    ] {
        let request = SchemaRequest {
            kind: Some(kind),
            ..SchemaRequest::default()
        };
        let document = schema_json(&project.view(), &request);
        let entries = document["entity_kinds"].as_array().unwrap();
        assert_eq!(entries.len(), 1, "{kind}: {document}");
        assert_eq!(entries[0]["name"], kind);
        assert_eq!(labels(&document), edges, "{kind}");
    }
}

#[specforge_test(requirement = "FEATURE-120")]
fn an_unknown_kind_is_refused_naming_the_closest() {
    let project = project();
    let request = SchemaRequest {
        kind: Some("behaviour"),
        ..SchemaRequest::default()
    };
    let error = schema(&project.view(), &request).unwrap_err();
    assert_eq!(error.error.code, "unknown_kind");
    assert_eq!(error.error.message, "unknown entity kind 'behaviour'");
    assert_eq!(
        error.error.suggestion.as_deref(),
        Some("did you mean 'behavior'?")
    );
}

#[specforge_test(requirement = "FEATURE-120")]
fn serve_schema_contract() {
    let project = project();
    let view = project.view();

    // ensures: full_schema_output
    let full = schema_json(&view, &SchemaRequest::default());
    assert_eq!(full["entity_kinds"].as_array().unwrap().len(), 3);
    assert!(full["edge_types"].is_array());

    // ensures: kind_filter_supported
    let request = SchemaRequest {
        kind: Some("behavior"),
        ..SchemaRequest::default()
    };
    let filtered = schema_json(&view, &request);
    assert_eq!(filtered["entity_kinds"][0]["name"], "behavior");

    // Without edges, with the rules: what include_edges and
    // include_validation_rules select.
    let request = SchemaRequest {
        edges: false,
        validation_rules: true,
        ..SchemaRequest::default()
    };
    let trimmed = schema_json(&view, &request);
    assert!(trimmed.get("edge_types").is_none(), "{trimmed}");
    assert_eq!(trimmed["validation_rules"][0]["code"], "t.soft/W901");
    assert_eq!(trimmed["validation_rules"][0]["extension"], "@t/soft");

    // error for unknown kind
    let request = SchemaRequest {
        kind: Some("nonexistent"),
        ..SchemaRequest::default()
    };
    assert!(schema(&view, &request).is_err());
}

#[test]
fn json_schema_refuses_dot() {
    let project = project();
    let error = json_schema(&project.view(), Format::Dot).unwrap_err();
    assert_eq!(error.code, "invalid_input");
    assert_eq!(
        error.message,
        "Unknown format: dot. Expected: graph, context, brief"
    );

    let published: Value = plain(json_schema(&project.view(), Format::Graph).unwrap());
    assert_eq!(
        published["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
}

#[specforge_test(requirement = "INVARIANT-067")]
fn schema_states_which_field_a_refusal_is_about() {
    use specforge_ops::read::schema::SchemaField;
    let request = SchemaRequest {
        kind: Some("behaviour"),
        ..SchemaRequest::default()
    };
    let refusal = schema(&project().view(), &request).unwrap_err();
    assert_eq!(refusal.subject, Some(SchemaField::Kind));
}

/// The end-to-end schema tests, which `specforge-cli` ran through the binary: the same requests, over a compiled
/// project. The `published-schemas` gate check runs this module.
mod published {
    use crate::compiled_support::{
        TestProject, built, built_on_gsd, checked, exported, exported_text, exported_with,
        published, schema_of, specs,
    };
    use specforge_ops::analysis::check::CheckOptions;
    use specforge_ops::read::export::{FORMAT, Format, Request, Schema};
    use specforge_ops::read::schema::{self, SchemaRequest};
    use specforge_ops::view::ProjectView;
    use specforge_project::CompiledProject;
    use specforge_test_macros::test as specforge_test;
    use std::collections::BTreeSet;

    /// specs::ROADMAP in a project that enables specs::GSD, so the schema has
    /// registered kinds and edge types.
    fn gsd_project() -> (TestProject, CompiledProject) {
        let project = TestProject::new()
            .enabling(&specs::GSD)
            .config(|c| c["spec_root"] = "spec".into())
            .file("spec/main.spec", specs::ROADMAP);
        let compiled = project.compile();
        (project, compiled)
    }

    /// The kinds specs::ROADMAP holds, among those @gsd/core registers.
    const ROADMAP_KINDS: [&str; 4] = ["decision", "milestone", "phase", "requirement"];

    /// The edge types of the reference fields specs::ROADMAP writes.
    const ROADMAP_EDGE_TYPES: [&str; 4] = [
        "DecisionPhase",
        "PhaseDependsOn",
        "PhaseMilestone",
        "PhaseRequirements",
    ];

    /// Field `name` of kind `kind` in a `specforge schema` document.
    fn field<'a>(schema: &'a serde_json::Value, kind: &str, name: &str) -> &'a serde_json::Value {
        let kinds = schema["entity_kinds"].as_array().unwrap();
        let declared = kinds.iter().find(|k| k["name"] == kind).unwrap();
        let fields = declared["fields"].as_array().unwrap();
        fields.iter().find(|f| f["name"] == name).unwrap()
    }

    /// The format `name` is, as `--format` parses it.
    fn format_named(name: &str) -> Format {
        FORMAT
            .parse(name)
            .unwrap_or_else(|_| panic!("a format: {name}"))
    }

    /// `specforge export --format <name>`, parsed.
    fn export_in(project: &CompiledProject, name: &str) -> serde_json::Value {
        exported_with(
            project,
            &Request {
                format: Some(format_named(name)),
                ..Default::default()
            },
        )
    }

    /// `specforge schema --publish --format <name>`.
    fn published_in(project: &CompiledProject, name: &str) -> serde_json::Value {
        published(project, format_named(name))
    }

    fn strings(value: &serde_json::Value) -> BTreeSet<String> {
        value
            .as_array()
            .unwrap_or_else(|| panic!("not an array: {value}"))
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    }

    fn names(list: &serde_json::Value, key: &str) -> BTreeSet<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|v| v[key].as_str().unwrap().to_string())
            .collect()
    }

    /// Whether `specforge schema --kind <kind>` is refused (exit 1).
    fn schema_refused(project: &CompiledProject, kind: &str) -> bool {
        schema::schema(
            &ProjectView::of(project),
            &SchemaRequest {
                kind: Some(kind),
                ..Default::default()
            },
        )
        .is_err()
    }

    // --- Phase 1d: Schema command tests ---

    #[specforge_test(requirement = "FEATURE-120")]
    fn schema_command_outputs_valid_json() {
        let (_project, compiled) = gsd_project();
        let parsed = schema_of(&compiled, &SchemaRequest::default());

        assert_eq!(
            parsed["schema_version"],
            serde_json::json!({"major": 1, "minor": 0, "patch": 0})
        );
        assert_eq!(
            names(&parsed["extensions"], "name"),
            strings(&serde_json::json!(["@gsd/core", "@specforge/checks"]))
        );
        // The kinds the roadmap uses are registered, with their field definitions.
        let kinds = names(&parsed["entity_kinds"], "name");
        assert!(
            ROADMAP_KINDS.iter().all(|k| kinds.contains(*k)),
            "{kinds:?}"
        );
        let goal = field(&parsed, "phase", "goal");
        assert_eq!(
            (&goal["field_type"], &goal["required"]),
            (&"string".into(), &true.into())
        );
        assert_eq!(goal["source_extension"], "@gsd/core");
        let depends_on = field(&parsed, "phase", "depends_on");
        assert_eq!(depends_on["field_type"], "reference_list");
        assert_eq!(depends_on["edge"], "PhaseDependsOn");
        let tier = field(&parsed, "requirement", "tier");
        assert_eq!(tier["field_type"], "enum");
        assert_eq!(
            tier["enum_values"],
            serde_json::json!(["v1", "v2", "out_of_scope"])
        );
        // And its edge types.
        let edge_types = names(&parsed["edge_types"], "label");
        for label in ROADMAP_EDGE_TYPES {
            assert!(
                edge_types.contains(label),
                "{label} missing: {edge_types:?}"
            );
        }
    }

    #[test]
    fn schema_kind_filter_returns_single_kind() {
        let (_project, compiled) = gsd_project();
        let phase = schema_of(
            &compiled,
            &SchemaRequest {
                kind: Some("phase"),
                ..Default::default()
            },
        );
        assert_eq!(
            names(&phase["entity_kinds"], "name"),
            strings(&serde_json::json!(["phase"]))
        );

        // Untyped on purpose: with no extension the schema registers no kind,
        // so any kind filter is refused (kind not found; the command exits 1).
        let (_bare, bare) = built(&[("main.spec", specs::REQUIREMENTS)]);
        assert!(schema_refused(&bare, "requirement"));
    }

    #[test]
    fn schema_kind_filter_unknown_exits_one() {
        let (_project, compiled) = gsd_project();

        assert!(schema_refused(&compiled, "nonexistent_kind"));
    }

    #[specforge_test(requirement = "FEATURE-048")]
    fn schema_publish_produces_json_schema_draft() {
        let (_gsd, with_gsd) = gsd_project();
        let (_bare, bare) = built(&[("main.spec", specs::REQUIREMENTS)]);
        for compiled in [&with_gsd, &bare] {
            let parsed = published(compiled, Format::Graph);
            assert_eq!(
                parsed["$schema"], "https://json-schema.org/draft/2020-12/schema",
                "published schema should have $schema field"
            );
            assert_eq!(parsed["title"], "SpecForge Graph Protocol");
            // Every keyword is one the in-repo checker reads, or an annotation.
            assert_eq!(
                specforge_common::shape::unchecked_keywords(&parsed),
                Vec::<String>::new()
            );
        }
    }

    #[specforge_test(requirement = "FEATURE-048")]
    fn schema_publish_validates_a_real_export() {
        let (_project, compiled) = gsd_project();
        let published = published(&compiled, Format::Graph);
        let export = exported(&compiled);

        // The export carries an edge for every reference field the spec fills,
        // each labelled with the field's name.
        let labels = names(&export["edges"], "label");
        assert_eq!(
            labels,
            strings(&serde_json::json!([
                "depends_on",
                "milestone",
                "phase",
                "requirements"
            ]))
        );

        let errors = conforms(&published, &export);
        assert!(
            errors.is_empty(),
            "the export does not validate against the published schema:\n{}",
            errors.join("\n")
        );

        // The checker does reject what the schema forbids.
        let mut broken = export.clone();
        broken["edges"][0]["label"] = serde_json::json!(7);
        broken["nodes"][0]["kind"] = serde_json::json!("no_such_kind");
        let rejected = conforms(&published, &broken);
        assert_eq!(rejected.len(), 2, "{rejected:?}");
        assert!(
            rejected.contains(&"$.edges[0].label: expected string, got integer".to_string()),
            "{rejected:?}"
        );
        assert!(
            rejected
                .iter()
                .any(|m| m.starts_with("$.nodes[0]: matches 0 of the ")
                    && m.ends_with(" oneOf schemas")),
            "{rejected:?}"
        );
    }

    #[specforge_test(requirement = "FEATURE-018")]
    fn schema_publish_validates_an_export_with_coerced_values() {
        let project = TestProject::new()
            .enabling(&specs::GSD)
            .config(|c| c["spec_root"] = "spec".into())
            .files(&[(
                "spec/main.spec",
                "milestone v1 \"V1\" {\n  accomplishments \"just a string\"\n}\n",
            )]);
        // A quoted integer coerced to a number: `@test/vocabulary` declares `rpn` an integer.
        let fm = "failure_mode fm1 \"F\" {\n  cause \"c\"\n  effect \"e\"\n  severity high\n  rpn \"12\"\n}\n";
        let rpn = crate::vocabulary::compile(&[("main.spec", fm)]);
        for compiled in [&project.compile(), &rpn.project] {
            let errors = conforms(&published(compiled, Format::Graph), &exported(compiled));
            assert!(
                errors.is_empty(),
                "the export does not validate against the published schema:\n{}",
                errors.join("\n")
            );
        }
    }

    #[specforge_test(requirement = "FEATURE-048")]
    fn schema_publish_includes_node_kind_enum() {
        let (_project, compiled) = gsd_project();
        let parsed = published(&compiled, Format::Graph);

        // One node branch per kind an export can hold: the registered ones and
        // the structural `ref` and `spec`.
        let kinds = published_node_kinds(&parsed);
        let structural: BTreeSet<String> = specforge_common::structural::NODE_KINDS
            .iter()
            .map(|k| k.to_string())
            .collect();
        let declared: BTreeSet<String> = kinds.difference(&structural).cloned().collect();
        assert!(
            ROADMAP_KINDS.iter().all(|k| declared.contains(*k)),
            "the node branches list every registered kind: {declared:?}"
        );
        // The same set `specforge schema` reports as registered.
        let registered = schema_of(&compiled, &SchemaRequest::default());
        assert_eq!(declared, names(&registered["entity_kinds"], "name"));
    }

    #[specforge_test(requirement = "FEATURE-048")]
    fn schema_publish_includes_edge_label_enum() {
        let (_project, compiled) = gsd_project();
        let parsed = published(&compiled, Format::Graph);

        // The embedded schema block names every registered edge type, no more.
        let edge_type =
            &parsed["$defs"]["GraphProtocolSchema"]["properties"]["edge_types"]["items"];
        let label = &edge_type["properties"]["label"];
        assert_eq!(label["type"], "string");
        let listed = strings(&label["enum"]);
        let registered = schema_of(&compiled, &SchemaRequest::default());
        assert_eq!(listed, names(&registered["edge_types"], "label"));
        for expected in ROADMAP_EDGE_TYPES {
            assert!(listed.contains(expected), "{expected} missing: {listed:?}");
        }

        // A graph edge is labelled by the field that declared it. The label is
        // open, and the fields that declare an edge type are its examples.
        let edge_label = &parsed["$defs"]["Edge"]["properties"]["label"];
        assert_eq!(edge_label["type"], "string");
        assert!(edge_label.get("enum").is_none(), "{edge_label}");
        let declaring: BTreeSet<String> = registered["entity_kinds"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|k| k["fields"].as_array().unwrap())
            .filter(|f| f["edge"].is_string())
            .map(|f| f["name"].as_str().unwrap().to_string())
            .collect();
        for written in ["depends_on", "milestone", "phase", "requirements"] {
            assert!(declaring.contains(written), "{written}: {declaring:?}");
        }
        assert_eq!(strings(&edge_label["examples"]), declaring);
    }

    #[specforge_test(requirement = "FEATURE-120")]
    fn export_v2_schema_has_entity_kinds() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::REQUIREMENTS)]);

        let parsed = exported(&compiled);
        assert_eq!(parsed["format_version"], "2.0");
        assert!(
            names(&parsed["schema"]["entity_kinds"], "name").contains("requirement"),
            "V2 schema should have entity_kinds: {}",
            parsed["schema"]
        );
    }

    #[specforge_test(requirement = "FEATURE-120")]
    fn export_v2_schema_has_edge_types() {
        let (_project, compiled) = gsd_project();
        let parsed = exported(&compiled);

        // Format 2.0, carrying the project's schema.
        assert_eq!(parsed["format_version"], "2.0");
        let registered = schema_of(&compiled, &SchemaRequest::default());
        assert_eq!(
            parsed["schema"], registered,
            "the embedded schema is the project's"
        );
        assert!(
            names(&parsed["schema"]["edge_types"], "label").contains("PhaseDependsOn"),
            "{}",
            parsed["schema"]["edge_types"]
        );

        // Without the schema, the export is not 2.0.
        let bare = exported_with(
            &compiled,
            &Request {
                format: Some(Format::Graph),
                schema: Schema::Without,
                ..Default::default()
            },
        );
        assert!(bare.get("schema").is_none());
        assert_ne!(bare["format_version"], "2.0");
    }

    #[specforge_test(requirement = "FEATURE-048")]
    fn export_schema_version_negotiation() {
        let (_project, compiled) = built_on_gsd(&[("main.spec", specs::REQUIREMENTS)]);
        let versioned = |version: &'static str| {
            exported_text(
                &compiled,
                &Request {
                    format: Some(Format::Graph),
                    schema_version: Some(version),
                    ..Default::default()
                },
            )
        };

        // Valid version (1.0.0 matches the current schema version)
        assert!(versioned("1.0.0").is_ok(), "1.0.0 should be accepted");

        // Another major version: refused (the command exits 1 with `error[incompatible_schema_version]`)
        let refused = versioned("99.0.0").expect_err("another major version is refused");
        assert_eq!(refused.error.code, "incompatible_schema_version");
    }

    #[specforge_test(requirement = "FEATURE-120")]
    fn export_scoped_v2_references_schema() {
        let (_project, compiled) = built(&[(
            "main.spec",
            r#"
feature alpha "A" { problem "p" solution "s" }
behavior gamma "G" { contract "first" features [alpha] }
"#,
        )]);

        let parsed = exported_with(
            &compiled,
            &Request {
                format: Some(Format::Graph),
                scope: Some("alpha"),
                ..Default::default()
            },
        );
        assert_eq!(parsed["format_version"], "2.0");
        assert!(
            parsed.get("schema").is_none(),
            "scoped V2 must not embed the full schema"
        );
        assert!(
            parsed["schema_ref"]["url"].is_string(),
            "scoped V2 carries a schema_ref url"
        );
        assert_eq!(
            parsed["schema_ref"]["content_hash"].as_str().unwrap().len(),
            64,
            "schema_ref content_hash is a sha256 hex digest"
        );
    }

    #[test]
    fn schema_publish_describes_the_requested_format() {
        let project = TestProject::new()
            .config(|c| {
                c["name"] = "s".into();
                c["spec_root"] = "src".into();
            })
            .enabling(&specs::GSD)
            .file("src/a.spec", specs::REQUIREMENTS);
        let compiled = project.compile();

        let run = |fmt: &str| {
            let v = published_in(&compiled, fmt);
            let items = v["properties"]["nodes"]["items"].clone();
            match items["oneOf"].as_array().and_then(|b| b.first()) {
                // The first branch of a graph document, resolved.
                Some(first) => {
                    let name = first["$ref"]
                        .as_str()
                        .unwrap()
                        .trim_start_matches("#/$defs/");
                    let mut resolved = v["$defs"][name].clone();
                    resolved["oneOf"] = items["oneOf"].clone();
                    resolved
                }
                None => items,
            }
        };

        // A graph node is one branch per kind (`full` is the first, with the
        // branch list), each requiring the full node.
        let full = run("graph");
        assert!(
            full["oneOf"]
                .as_array()
                .is_some_and(|branches| branches.len() > 2),
            "graph schema has a branch per kind"
        );
        assert_eq!(
            full["required"],
            serde_json::json!(["id", "kind", "file", "line", "fields"]),
            "graph schema describes full nodes"
        );

        let context = run("context");
        assert_eq!(
            context["required"],
            serde_json::json!(["id", "kind"]),
            "context schema describes context nodes (no file/line/fields required)"
        );
        assert!(
            context["properties"].get("verify").is_some(),
            "context schema knows the verify field"
        );
        assert!(context["properties"].get("file").is_none());

        let brief = run("brief");
        assert_eq!(
            brief["properties"]
                .as_object()
                .map(|o| o.keys().cloned().collect::<Vec<_>>()),
            Some(vec![
                "coverage_status".into(),
                "id".into(),
                "kind".into(),
                "title".into()
            ]),
            "brief schema exposes exactly id/kind/title and the optional coverage_status"
        );
    }

    // --- Exports validate against what is published (ADR 0064) ---

    /// The messages for which `export` does not conform to `published`: the
    /// published schema's own keywords are held to the checker's, the export is
    /// checked against it, and a node that fails is checked against its kind's
    /// branch so a message names the field.
    fn conforms(published: &serde_json::Value, export: &serde_json::Value) -> Vec<String> {
        use specforge_common::shape::{unchecked_keywords, violations};
        let unchecked = unchecked_keywords(published);
        assert!(
            unchecked.is_empty(),
            "keywords the checker ignores: {unchecked:?}"
        );
        let mut messages = violations(published, export);
        if messages.is_empty() {
            return messages;
        }
        for (i, node) in export["nodes"].as_array().into_iter().flatten().enumerate() {
            let Some(kind) = node["kind"].as_str() else {
                continue;
            };
            if published["$defs"].get(format!("node_{kind}")).is_none() {
                continue;
            }
            let branch = serde_json::json!({
                "$ref": format!("#/$defs/node_{kind}"),
                "$defs": published["$defs"],
            });
            messages.extend(
                violations(&branch, node)
                    .into_iter()
                    .map(|m| format!("$.nodes[{i}]{}", &m[1..])),
            );
        }
        messages
    }

    /// The kinds a graph document's node branches name.
    fn published_node_kinds(published: &serde_json::Value) -> BTreeSet<String> {
        published["properties"]["nodes"]["items"]["oneOf"]
            .as_array()
            .expect("a graph document has a branch per kind")
            .iter()
            .map(|branch| {
                branch["$ref"]
                    .as_str()
                    .and_then(|r| r.strip_prefix("#/$defs/node_"))
                    .expect("a node branch")
                    .to_string()
            })
            .collect()
    }

    /// A copy of `<repo>/<rel>`; for the repository itself, only `specforge.json` and `spec/`. `export` records the
    /// schema cache in the project it exports, so a test never exports a committed directory.
    fn copy_project(rel: &str) -> TestProject {
        let repo = specforge_repo_root::repo_root();
        if rel == "." {
            TestProject::new()
                .raw_config(std::fs::read(repo.join("specforge.json")).unwrap())
                .copy_in(repo.join("spec"), "spec")
        } else {
            TestProject::copy_of(repo.join(rel))
        }
    }

    /// The projects whose exports must validate against what they publish.
    const PUBLISHED_PROJECTS: [&str; 9] = [
        ".",
        "integrations/rust",
        "examples/todo-app",
        "examples/shop",
        "crates/surfaces/cli/tests/fixtures/parity/clean",
        "crates/surfaces/cli/tests/fixtures/parity/one_criterion",
        "crates/surfaces/cli/tests/fixtures/read_views/rv1",
        "crates/surfaces/cli/tests/fixtures/coverage/fx1",
        "xtask/tests/fixtures/requirement-links",
    ];

    /// Every named format's export of the project against the format's published
    /// schema; one message per violation, prefixed by the format.
    fn export_violations(project: &CompiledProject, formats: &[&str]) -> Vec<String> {
        let mut messages = Vec::new();
        for format in formats {
            let published = published_in(project, format);
            let export = export_in(project, format);
            messages.extend(
                conforms(&published, &export)
                    .into_iter()
                    .map(|m| format!("{format}: {m}")),
            );
        }
        messages
    }

    #[specforge_test(requirement = "FEATURE-048")]
    fn agent_exports_validate_against_their_published_schema() {
        let spec = format!(
            "spec \"fixture\" {{\n  version \"1.0\"\n}}\n{}",
            specs::REQUIREMENTS
        );
        let project = TestProject::new()
            .enabling(&specs::GSD)
            .config(|c| c["spec_root"] = "spec".into())
            .files(&[("spec/main.spec", &spec)]);
        let compiled = project.compile();
        for with_schema in [false, true] {
            for format in ["context", "brief"] {
                let published = published_in(&compiled, format);
                let export = exported_with(
                    &compiled,
                    &Request {
                        format: Some(format_named(format)),
                        schema: if with_schema {
                            Schema::With
                        } else {
                            Schema::Default
                        },
                        ..Default::default()
                    },
                );
                let messages = conforms(&published, &export);
                assert!(
                    messages.is_empty(),
                    "{format} (with_schema {with_schema}):\n{}",
                    messages.join("\n")
                );
            }
        }
    }

    /// A project of the roadmap kinds writing a block list, an enum list, a date, a string list, an enum and a bool.
    const ADMITTED_SPEC: &str = r#"spec "fixture" {
  version "1.0"
}

project halo "Halo" {
  name       "Halo"
  what       "A desk lamp that follows the day"
  core_value "Light that needs no setup"
  context    "A small hardware launch"
  constraints [
    { kind budget what "One production run" why "the approved budget" },
  ]
}

requirement LIGHT-01 "Light that follows the day" {
  text     "The lamp warms its colour through the afternoon"
  category "Product"
  tier     v1
  defined  2026-07-02
  shapes   [numeric_range, stateful]
}

milestone v1 "Launch" {
  goal            "Ship the lamp"
  accomplishments ["The lamp ships"]
}

phase 01 "Product" {
  milestone        v1
  slug             "product"
  goal             "The light behaves as promised"
  mode             standard
  requirements     [LIGHT-01]
  success_criteria ["The shift is visible", "The dial works alone"]
}

decision dial_only "One dial" {
  phase         01
  text          "Every control is on the dial"
  origin        context
  reversibility costly
  settled       true
}
"#;

    #[specforge_test(requirement = "FEATURE-048")]
    fn an_export_of_a_project_check_admits_validates_against_its_published_schema() {
        let project = TestProject::new()
            .enabling(&specs::GSD)
            .config(|c| c["spec_root"] = "spec".into())
            .files(&[("spec/main.spec", ADMITTED_SPEC)]);
        let compiled = project.compile();
        assert!(checked(&compiled, CheckOptions::default()).ok());
        let messages = export_violations(&compiled, &["graph", "context", "brief"]);
        assert!(messages.is_empty(), "{}", messages.join("\n"));
    }

    #[specforge_test(requirement = "FEATURE-001")]
    #[specforge_test(requirement = "FEATURE-048")]
    fn this_repository_and_its_example_projects_export_what_they_publish() {
        for rel in PUBLISHED_PROJECTS {
            let project = copy_project(rel);
            let compiled = project.compile();
            assert!(checked(&compiled, CheckOptions::default()).ok(), "{rel}");
            let messages = export_violations(&compiled, &["graph", "context", "brief"]);
            assert!(messages.is_empty(), "{rel}:\n{}", messages.join("\n"));
        }
    }
}
