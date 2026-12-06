//! Golden: the SDK's builders must declare what the `@gsd/core` builtin
//! declares: its handshake (its starter included), one of its kinds (`methodology`) and its first
//! validation rule (E107). (The typed round trip of every committed blob's declaration
//! is `crates/runtime/component/tests/declarations.rs`.) This is the pin behind "typed descriptors
//! shared wire-exact with the host" (wayfinder map #1, ticket #2).
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_extension_sdk::{
    ContributionsBuilder, ExtensionDeclaration, ExtensionMeta, HandshakeResponse, PeerDependency,
    prelude::*,
};
use specforge_protocol_types::DeclaredCategory;

/// The checkpoint time E107 asks for: an RFC 3339 UTC instant.
const TIMESTAMP: &str = "^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)([.][0-9]+)?Z$";

fn gsd_core_builder() -> ContributionsBuilder {
    let mut meta = ExtensionMeta::new("@gsd/core", "1.1.0");
    meta.short = Some("gsd".to_string());
    meta.description = Some(
        "GSD in SpecForge: project, roadmap, plans, execution, verification and their checks"
            .to_string(),
    );
    meta.keywords = vec!["tracks:gsd-core@1.24.0".to_string()];
    meta.peer_dependencies = [("@code/core", true), ("@specforge/checks", false)]
        .map(|(name, optional)| PeerDependency {
            name: name.to_string(),
            version: "^1.0".to_string(),
            optional,
        })
        .to_vec();

    let mut b = ContributionsBuilder::new(meta);
    b.starter_template(include_str!("../../../../gsd/core/src/starter.spec"));
    b.kind("methodology", |k| {
        k.description("A recorded methodology (GSD METHODOLOGY.md)")
            .field("name", |f| {
                f.field_type(FieldType::String).required();
            });
        for name in ["diagnoses", "recommends", "apply_when"] {
            k.field(name, |f| {
                f.field_type(FieldType::String);
            });
        }
    });
    b.rule("E107", |r| {
        r.check(CheckKind::FieldValueConstraint)
            .target_kind("discussion")
            .field("checkpoint.timestamp")
            .constraint(|c| {
                c.kind(ConstraintKind::Matches).pattern(TIMESTAMP);
            })
            .severity(ValidationSeverity::Error)
            .message_template(
                "{kind} '{id}' has '{value}' where a time like 2026-10-28T09:30:00Z belongs",
            );
    });
    b
}

/// The pinned wire declaration of a builtin
/// (`crates/runtime/component/tests/declarations/<dir>/`, generated from the
/// vendored blob by `xtask revendor`).
fn pinned(dir: &str, file: &str) -> String {
    let path = specforge_repo_root::repo_root()
        .join("crates/runtime/component/tests/declarations")
        .join(dir)
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A pinned declaration, loaded as a host loads it.
fn load_pinned(dir: &str) -> ExtensionDeclaration {
    let handshake: HandshakeResponse =
        serde_json::from_str(&pinned(dir, "handshake.json")).unwrap();
    ExtensionDeclaration::from_wire(
        handshake,
        |category| {
            Ok(
                serde_json::from_str(&pinned(dir, &format!("describe_{}.json", category.name())))
                    .unwrap(),
            )
        },
        |key| panic!("{dir}: unknown key {key:?}"),
    )
    .unwrap_or_else(|e| panic!("{dir}: {e}"))
}

/// What the SDK builders declare is exactly what the builtin declares for
/// the same contributions.
#[test]
fn the_builders_declare_what_the_builtin_declares() {
    let built = gsd_core_builder().declaration();
    let gsd = load_pinned("gsd_core");
    assert_eq!(built.handshake, gsd.handshake, "handshake");
    let methodology = &built.entities[0];
    let builtin = gsd
        .entities
        .iter()
        .find(|k| k.name == methodology.name)
        .expect("@gsd/core declares methodology");
    assert_eq!(methodology.description, builtin.description);
    assert_eq!(methodology.dot_shape, builtin.dot_shape);
    assert_eq!(
        methodology.fields.len(),
        builtin.fields.len(),
        "every field"
    );
    for field in &methodology.fields {
        let declared = builtin
            .fields
            .iter()
            .find(|f| f.name == field.name)
            .unwrap_or_else(|| panic!("@gsd/core declares {}", field.name));
        assert_eq!(field, declared, "field {}", field.name);
    }
    assert_eq!(
        built.validation_rules[0], gsd.validation_rules[0],
        "E107 rule"
    );
}

#[test]
fn contributions_are_read_from_the_declaration() {
    let declaration = gsd_core_builder().declaration();
    assert!(declaration.declares(DeclaredCategory::Entities));
    assert!(declaration.declares(DeclaredCategory::ValidationRules));
    assert!(!declaration.handshake.providers);
}

#[test]
fn mock_host_pins_wire_output() {
    use specforge_extension_sdk::testing::MockHost;
    let host = MockHost::new(gsd_core_builder());
    host.assert_describe(
        "validation_rules",
        r#"{ "category": "validation_rules", "items": [ { "check": "field_value_constraint", "code": "E107", "constraint": { "kind": "matches", "pattern": "^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)([.][0-9]+)?Z$", "values": [] }, "edge_type": null, "field": "checkpoint.timestamp", "message_template": "{kind} '{id}' has '{value}' where a time like 2026-10-28T09:30:00Z belongs", "severity": "error", "target_kind": "discussion", "wasm_function": null } ] }"#,
    );
}

/// No builtin outside `@gsd/core` and `@gsd/import` contributes to a host (ADR 0292): its pinned `surfaces` holds
/// none of the four kinds. `@gsd/core` (`gsd_core`) contributes agents, skills, slash commands and hooks by design
/// (ADR 0373 D7), and `@gsd/import` (`gsd_import`) declares its command's file inputs (ADR 0391), so their
/// directories are not read. A guest that declares none writes none of the four keys: the SDK's `@gsd/core` mirror
/// declares only a handshake, a kind and a rule, so its wire omits them.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn the_builtins_declare_no_host_contribution() {
    let root = specforge_repo_root::repo_root().join("crates/runtime/component/tests/declarations");
    let mut checked = 0;
    for dir in std::fs::read_dir(&root).unwrap() {
        let dir = dir.unwrap().path();
        // The builtins outside `@gsd/core` and `@gsd/import`, and the pinned examples (ADR 0373 D7).
        if dir
            .file_name()
            .is_some_and(|name| name == "gsd_core" || name == "gsd_import")
        {
            continue;
        }
        let surfaces = dir.join("describe_surfaces.json");
        let Ok(text) = std::fs::read_to_string(&surfaces) else {
            continue;
        };
        let described: serde_json::Value = serde_json::from_str(&text).unwrap();
        for item in described["items"].as_array().into_iter().flatten() {
            for key in ["agents", "skills", "slash_commands", "hooks"] {
                assert!(item.get(key).is_none(), "{}: {key}", surfaces.display());
            }
            for command in item["commands"].as_array().into_iter().flatten() {
                assert!(command.get("inputs").is_none(), "{}", surfaces.display());
            }
        }
        checked += 1;
    }
    assert!(checked >= 5, "the builtins' surfaces were read: {checked}");
    let declared = gsd_core_builder().declaration();
    let wire = serde_json::to_value(&declared.surfaces).unwrap();
    for key in ["agents", "skills", "slash_commands", "hooks"] {
        assert!(wire.get(key).is_none(), "{wire}");
    }
}

/// Each host contribution a guest declares is on the wire as a host reads it, and its exports are routed.
#[test]
fn a_guest_declares_each_host_contribution() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@acme/flow", "1.0.0"));
    c.prompt("plan_phase", |p| {
        p.title("Plan")
            .description("Plan")
            .handler(|_| Ok(PromptOutput::user("go")));
    });
    c.command("stats", |s| {
        s.title("Stats")
            .description("Stats")
            .input(Input::State)
            .handler(|_| CommandOutput::ok(""));
    });
    c.agent("flow-planner", |a| {
        a.description("Plans")
            .tools(&["read", "mcp:context7/*"])
            .model("setting:models.planner")
            .variant("compact");
    });
    c.skill("flow-context", |s| {
        s.description("Routes").tools(&["read"]);
    });
    c.slash_prompt("plan_phase", |s| {
        s.tools(&["read"]).effort("max");
    });
    c.slash_command("stats", |s| {
        s.tools(&["read"]);
    });
    c.hook("write_guard", HookEvent::PreTool, |h| {
        h.description("Guards")
            .tools(&["write"])
            .on_failure_deny()
            .timeout_ms(3_000)
            .input(Input::State)
            .handler(|_| Ok(HookOutput::deny("no")));
    });
    c.render(|call| Ok(format!("# {}", call.id())));
    let surfaces = serde_json::to_value(c.declaration().surfaces).unwrap();
    assert_eq!(surfaces["agents"][0]["variants"][0], "compact");
    assert_eq!(surfaces["skills"][0]["id"], "flow-context");
    assert_eq!(surfaces["slash_commands"][0]["prompt"], "plan_phase");
    assert_eq!(surfaces["slash_commands"][1]["command"], "stats");
    assert_eq!(surfaces["hooks"][0]["export"], "hook__write_guard");
    assert_eq!(surfaces["hooks"][0]["timeout_ms"], 3_000);
    assert_eq!(surfaces["hooks"][0]["on_failure"], "deny");
    assert_eq!(
        surfaces["commands"][0]["inputs"],
        serde_json::json!([{"input": "state"}])
    );
}
