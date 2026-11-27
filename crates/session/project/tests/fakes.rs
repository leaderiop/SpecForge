//! The project crate's declaring fakes, served in process (`TestProject::serving`). A fake stands in for no
//! builtin: it declares the kinds, fields, edges and rules a test's specs use, and nothing else. Each is a third
//! party under `@test/`, so its codes are its own and are reported qualified (`test.governance/W003`).

use specforge_extension_sdk::prelude::*;
use specforge_wasm::testing::InProcessRuntime;

/// Rules a project keeps: `invariant` and `constraint`, and a rule naming an invariant nothing references. Like
/// the retired governance blob, it reaches past itself: it enhances [`DESIGN`]'s `behavior`, an optional peer.
pub const GOVERNANCE: &str = "@test/governance";
/// Formal kinds (`property`, `process`, `protocol`) and the fields it adds to the other two fakes' kinds.
pub const FORMAL: &str = "@test/formal";
/// Steps, records and interfaces: `behavior`, `event`, `type` and `port`, and a type or an event nothing references.
pub const DESIGN: &str = "@test/design";
/// Planned work: `feature` (with an `owner` and `refs` a check can read), `journey`, `module` and `milestone`, a
/// feature nothing references, and the dependency cycles between features and between modules.
pub const PLANNING: &str = "@test/planning";
/// Verify obligations: `behavior` made testable, and a behavior that declares none reported.
pub const TESTING: &str = "@test/testing";

/// [`runtime`], with the builtins' component beside it: for a test that enables a builtin too
/// (`@specforge/checks`).
pub fn beside_builtins(names: &[&str]) -> InProcessRuntime {
    runtime(names).beside(specforge_project::testing::component_runtime())
}

/// An in-process runtime serving the fakes `names` names.
pub fn runtime(names: &[&str]) -> InProcessRuntime {
    names
        .iter()
        .fold(InProcessRuntime::new(), |runtime, name| match *name {
            GOVERNANCE => runtime.with(governance),
            FORMAL => runtime.with(formal),
            DESIGN => runtime.with(design),
            PLANNING => runtime.with(planning),
            TESTING => runtime.with(testing),
            other => panic!("no fake is named {other}"),
        })
}

fn string(k: &mut KindBuilder, names: &[&str]) {
    for name in names {
        k.field(name, |f| {
            f.field_type(FieldType::String);
        });
    }
}

fn references(f: &mut FieldBuilder, edge: &str, target: &str) {
    f.field_type(FieldType::ReferenceList)
        .edge(edge)
        .target_kind(target);
}

fn edge(c: &mut ContributionsBuilder, label: &str, source: &str, target: &str) {
    c.edge(label, |e| {
        e.source_kind(source).target_kind(target);
    });
}

/// A `no_incoming_edges` warning `code` on `kind` (through `edge_type`, if any), catalogued as the fake's own.
fn unreferenced(
    c: &mut ContributionsBuilder,
    code: &str,
    kind: &str,
    edge_type: Option<&str>,
    message: &str,
) {
    c.code(code, |d| {
        d.title(message).explanation(message);
    });
    c.rule(code, |r| {
        r.check(CheckKind::NoIncomingEdges)
            .target_kind(kind)
            .message_template(message);
        if let Some(edge_type) = edge_type {
            r.edge_type(edge_type);
        }
    });
}

/// A `cycle_detection` rule `code` of `severity` over `kind`'s `edge_type` edges, catalogued as the fake's own.
fn cycle(
    c: &mut ContributionsBuilder,
    code: &str,
    severity: ValidationSeverity,
    kind: &str,
    edge_type: &str,
) {
    let message = format!("{kind} dependency cycle detected involving '{{id}}'");
    c.code(code, |d| {
        d.title(&message).explanation(&message);
    });
    c.rule(code, |r| {
        r.check(CheckKind::CycleDetection)
            .target_kind(kind)
            .edge_type(edge_type)
            .severity(severity)
            .message_template(&message);
    });
}

fn governance() -> ContributionsBuilder {
    let levels = Vocabulary::new(&["critical", "high", "medium", "low"]);
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(GOVERNANCE, "1.0.0"));
    c.optional_peer(DESIGN, "^1.0");
    c.enhance("behavior", |e| {
        e.field("waiver", |f| {
            f.field_type(FieldType::String);
        });
    });
    c.kind("invariant", |k| {
        k.field("guarantee", |f| {
            f.field_type(FieldType::String).required().normative();
        });
        k.field("risk", |f| {
            f.vocabulary(&levels);
        });
        string(k, &["description"]);
    });
    c.kind("constraint", |k| {
        k.field("category", |f| {
            f.field_type(FieldType::Identifier);
        });
        k.field("priority", |f| {
            f.vocabulary(&levels);
        });
        k.field("metric", |f| {
            f.field_type(FieldType::String)
                .normative()
                .proof_role("bound");
        });
        k.field("description", |f| {
            f.field_type(FieldType::String).required();
        });
        k.field("protects", |f| {
            references(f, "ConstraintProtectsInvariant", "invariant");
        });
    });
    edge(
        &mut c,
        "ConstraintProtectsInvariant",
        "constraint",
        "invariant",
    );
    unreferenced(
        &mut c,
        "W003",
        "invariant",
        None,
        "invariant '{id}' is not referenced by any entity",
    );
    c
}

fn formal() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(FORMAL, "1.0.0"));
    c.optional_peer(GOVERNANCE, "^1.0")
        .optional_peer(DESIGN, "^1.0");
    c.kind("property", |k| {
        k.field("expression", |f| {
            f.field_type(FieldType::String)
                .required()
                .normative()
                .proof_role("claim");
        });
        k.field("property_type", |f| {
            f.vocabulary(&Vocabulary::new(&["safety", "liveness", "fairness"]))
                .required();
        });
        string(k, &["scope", "description"]);
    });
    for kind in ["process", "protocol"] {
        c.kind(kind, |k| {
            k.field("alphabet", |f| {
                f.field_type(FieldType::StringList).required();
            });
            k.field("states", |f| {
                f.field_type(FieldType::StringList);
            });
            k.field("initial_state", |f| {
                f.field_type(FieldType::String).required();
            });
            string(k, &["description"]);
            if kind == "process" {
                string(k, &["composition"]);
                k.field("sub_processes", |f| {
                    references(f, "ProcessComposesProcess", "process");
                });
            } else {
                k.field("transitions", |f| {
                    f.field_type(FieldType::StringList);
                });
            }
        });
    }
    edge(&mut c, "ProcessComposesProcess", "process", "process");
    edge(&mut c, "BehaviorSatisfiesProperty", "behavior", "property");
    edge(&mut c, "EventFollowsProtocol", "event", "protocol");
    edge(&mut c, "EventParticipatesInProcess", "event", "process");
    c.enhance("invariant", |e| {
        e.field("expression", |f| {
            f.field_type(FieldType::String)
                .normative()
                .proof_role("claim");
        });
    });
    c.enhance("behavior", |e| {
        for block in ["requires", "ensures"] {
            e.field(block, |f| {
                f.field_type(FieldType::Block);
            });
        }
        e.field("satisfies", |f| {
            references(f, "BehaviorSatisfiesProperty", "property");
        });
    });
    c.enhance("event", |e| {
        e.field("follows_protocol", |f| {
            references(f, "EventFollowsProtocol", "protocol");
        });
        e.field("participates_in", |f| {
            references(f, "EventParticipatesInProcess", "process");
        });
        e.field("sync", |f| {
            f.field_type(FieldType::Block);
        });
    });
    unreferenced(
        &mut c,
        "W123",
        "property",
        Some("BehaviorSatisfiesProperty"),
        "property '{id}' is not referenced by any behavior",
    );
    unreferenced(
        &mut c,
        "W128",
        "protocol",
        Some("EventFollowsProtocol"),
        "protocol '{id}' is not referenced by any event",
    );
    unreferenced(
        &mut c,
        "W134",
        "process",
        None,
        "process '{id}' is not referenced by any entity",
    );
    c
}

fn design() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(DESIGN, "1.0.0"));
    c.optional_peer(GOVERNANCE, "^1.0");
    c.kind("behavior", |k| {
        k.field("contract", |f| {
            f.field_type(FieldType::String)
                .required()
                .headline()
                .normative();
        });
        k.field("category", |f| {
            f.field_type(FieldType::Identifier);
        });
        k.field("invariants", |f| {
            references(f, "BehaviorEnforcesInvariant", "invariant");
        });
        k.field("produces", |f| {
            references(f, "BehaviorProducesEvent", "event");
        });
        k.field("consumes", |f| {
            references(f, "BehaviorConsumesEvent", "event");
        });
    });
    c.kind("event", |k| {
        k.field("category", |f| {
            f.field_type(FieldType::Identifier);
        });
    });
    // Their bodies carry method signatures and type expressions: the core grammar reads them, the flag
    // hides none of its parse errors.
    c.kind("type", |k| {
        k.has_body_parser().declares_types().open_fields(true);
        k.field("composed_types", |f| {
            references(f, "TypeComposesType", "type");
            f.derived_from("type_expressions");
        });
        string(k, &["description"]);
    });
    c.kind("port", |k| {
        k.has_body_parser().open_fields(true);
        k.field("direction", |f| {
            f.vocabulary(&Vocabulary::new(&["inbound", "outbound", "bidirectional"]))
                .required();
        });
        string(k, &["category", "description"]);
        k.field("methods", |f| {
            f.field_type(FieldType::Block);
        });
        k.field("types", |f| {
            references(f, "PortReferencesType", "type");
            f.derived_from("method_signatures");
        });
    });
    edge(&mut c, "TypeComposesType", "type", "type");
    edge(&mut c, "PortReferencesType", "port", "type");
    edge(&mut c, "BehaviorEnforcesInvariant", "behavior", "invariant");
    edge(&mut c, "BehaviorProducesEvent", "behavior", "event");
    edge(&mut c, "BehaviorConsumesEvent", "behavior", "event");
    unreferenced(
        &mut c,
        "W002",
        "type",
        None,
        "type '{id}' is not referenced by any behavior, port, or type",
    );
    unreferenced(
        &mut c,
        "W007",
        "event",
        None,
        "event '{id}' is not produced by any behavior",
    );
    c
}

fn planning() -> ContributionsBuilder {
    let priority = Vocabulary::new(&["critical", "high", "medium", "low"]);
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(PLANNING, "1.0.0"));
    c.kind("feature", |k| {
        k.field("problem", |f| {
            f.field_type(FieldType::String).required();
        });
        string(k, &["solution", "owner"]);
        k.field("refs", |f| {
            f.field_type(FieldType::StringList);
        });
        k.field("status", |f| {
            f.vocabulary(&Vocabulary::new(&[
                "proposed", "accepted", "done", "deferred",
            ]));
        });
        k.field("priority", |f| {
            f.vocabulary(&priority);
        });
        k.field("depends_on", |f| {
            references(f, "FeatureDependsOn", "feature");
        });
    });
    c.kind("journey", |k| {
        k.field("flow", |f| {
            f.field_type(FieldType::StringList).required();
        });
        string(k, &["description"]);
        k.field("features", |f| {
            references(f, "JourneyExercisesFeature", "feature");
        });
    });
    c.kind("module", |k| {
        k.field("features", |f| {
            references(f, "ModuleContainsFeature", "feature");
        });
        k.field("depends_on", |f| {
            references(f, "ModuleDependsOn", "module");
        });
    });
    c.kind("milestone", |k| {
        k.field("status", |f| {
            f.vocabulary(&Vocabulary::new(&["planned", "in_progress", "completed"]));
        });
        k.field("features", |f| {
            references(f, "MilestoneDeliversFeature", "feature");
        });
        k.field("modules", |f| {
            references(f, "MilestoneScopesModule", "module");
        });
    });
    edge(&mut c, "FeatureDependsOn", "feature", "feature");
    edge(&mut c, "JourneyExercisesFeature", "journey", "feature");
    edge(&mut c, "ModuleContainsFeature", "module", "feature");
    edge(&mut c, "ModuleDependsOn", "module", "module");
    edge(&mut c, "MilestoneDeliversFeature", "milestone", "feature");
    edge(&mut c, "MilestoneScopesModule", "milestone", "module");
    unreferenced(
        &mut c,
        "W041",
        "feature",
        None,
        "feature '{id}' has no incoming edges",
    );
    cycle(
        &mut c,
        "E007",
        ValidationSeverity::Error,
        "module",
        "ModuleDependsOn",
    );
    cycle(
        &mut c,
        "W045",
        ValidationSeverity::Warning,
        "feature",
        "FeatureDependsOn",
    );
    c
}

fn testing() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(TESTING, "1.0.0"));
    c.optional_peer(DESIGN, "^1.0");
    c.enhance("behavior", |e| {
        e.verify_kinds(&["unit", "contract", "integration", "property", "performance"]);
    });
    let message = "behavior '{id}' declares no verify obligations";
    c.code("W004", |d| {
        d.title(message).explanation(message);
    });
    c.rule("W004", |r| {
        r.check(CheckKind::NoVerifyStatements)
            .target_kind("behavior")
            .field("verify")
            .message_template(message);
    });
    c
}
