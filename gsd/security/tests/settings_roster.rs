//! The four settings of `@gsd/security` against the vendored gsd-core 1.24.0 snapshot, and the auditor's model and
//! variant presets that follow `@gsd/core`.

use gsd_security::build;
#[path = "../../core/tests/common/prose.rs"]
mod prose;
use serde_json::Value;
use specforge_extension_sdk::testing::MockHost;

const CAPABILITIES: &str = include_str!(gsd_kit::snapshot!("capabilities.json"));
const DEFAULTS: &str = include_str!(gsd_kit::snapshot!("config-defaults.manifest.json"));
const CATALOG: &str = include_str!(gsd_kit::snapshot!("model-catalog.json"));

fn items() -> Vec<Value> {
    let host = MockHost::new(build());
    let text = host.describe_json("settings").expect("a settings category");
    let described: Value = serde_json::from_str(&text).expect("JSON");
    described["items"].as_array().expect("items").clone()
}

fn setting(items: &[Value], name: &str) -> Value {
    items
        .iter()
        .find(|i| i["kind"] == "setting" && i["name"] == name)
        .unwrap_or_else(|| panic!("no setting {name}"))
        .clone()
}

fn preset(items: &[Value], source: &str) -> Value {
    items
        .iter()
        .find(|i| i["kind"] == "preset" && i["source"] == source)
        .unwrap_or_else(|| panic!("no preset following {source}"))
        .clone()
}

#[test]
fn the_security_keys_match_gsd_core() {
    let items = items();
    let caps: Value = serde_json::from_str(CAPABILITIES).expect("capabilities");
    let defaults: Value = serde_json::from_str(DEFAULTS).expect("defaults");
    // exactly the capability's config keys, plus the core manifest's `security.injection_blocking`
    let mut want: Vec<String> = caps
        .as_object()
        .expect("object")
        .iter()
        .filter(|(_, v)| v["capability"] == "security")
        .map(|(k, _)| k.clone())
        .collect();
    want.push("security.injection_blocking".to_string());
    want.sort();
    let mut declared: Vec<String> = items
        .iter()
        .filter(|i| i["kind"] == "setting")
        .map(|i| i["name"].as_str().expect("name").to_string())
        // `workflow.text_mode` is core's, mirrored for the prompt (`settings.rs`)
        .filter(|n| n.starts_with("workflow.") || n.starts_with("security."))
        .filter(|n| n != "workflow.text_mode")
        .collect();
    declared.sort();
    assert_eq!(declared, want);

    assert_eq!(
        setting(&items, "workflow.security_enforcement")["default"],
        true
    );
    assert_eq!(defaults["workflow"]["security_enforcement"], true);
    let asvs = setting(&items, "workflow.security_asvs_level");
    assert_eq!(asvs["field_type"], "integer");
    assert_eq!(
        (asvs["minimum"].as_i64(), asvs["maximum"].as_i64()),
        (Some(1), Some(3))
    );
    assert_eq!(asvs["default"], defaults["workflow"]["security_asvs_level"]);
    let block_on = setting(&items, "workflow.security_block_on");
    assert_eq!(
        block_on["enum_values"],
        caps["workflow.security_block_on"]["values"]
    );
    assert_eq!(block_on["default"], "high");
    let blocking = setting(&items, "security.injection_blocking");
    assert_eq!(blocking["field_type"], "bool");
    assert_eq!(
        blocking["default"],
        defaults["security"]["injection_blocking"]
    );
}

#[test]
fn workflow_security_enforcement_gates_the_audit_and_its_judged_rules() {
    let enforcement = setting(&items(), "workflow.security_enforcement");
    assert_eq!(
        enforcement["gates"],
        serde_json::json!(["W301", "W302", "W303"])
    );
}

#[test]
fn the_auditor_model_follows_model_profile() {
    let catalog: Value = serde_json::from_str(CATALOG).expect("catalog");
    let row = &catalog["agents"]["gsd-security-auditor"];
    let items = items();
    let values = preset(&items, "@gsd/core:model_profile")["values"].clone();
    let key = "model_overrides.gsd-security-auditor";
    let tier = |alias: &Value| match alias.as_str() {
        Some("opus") => "heavy",
        Some("haiku") => "light",
        _ => "standard",
    };
    assert_eq!(values["quality"]["settings"][key], tier(&row["golden"]));
    assert_eq!(values["balanced"]["settings"][key], tier(&row["balanced"]));
    assert_eq!(values["budget"]["settings"][key], tier(&row["budget"]));
    assert_eq!(values["adaptive"]["settings"][key], row["routingTier"]);
    assert_eq!(values["quality"]["settings"][key], "heavy");
    assert_eq!(values["balanced"]["settings"][key], "standard");
    // `inherit` presets nothing: no model line is written
    assert!(values.get("inherit").is_none(), "{values}");
    assert!(setting(&items, key)["default"].is_null());
}

#[test]
fn the_variant_follows_compact_content() {
    let items = items();
    let variant = setting(&items, "specforge.agent_variant");
    assert_eq!(
        variant["enum_values"],
        serde_json::json!(["full", "compact"])
    );
    assert_eq!(variant["default"], "full");
    let values = preset(&items, "@gsd/core:workflow.compact_content")["values"].clone();
    assert_eq!(
        values["true"]["settings"]["specforge.agent_variant"],
        "compact"
    );
}

/// Core's `spec/settings.md` states the bounds and the default of `workflow.security_asvs_level`, and ACCEPTANCE how
/// many words the STRIDE category takes: each as `@gsd/security` declares it.
#[test]
fn the_docs_state_the_asvs_level_and_the_stride_words() {
    // read when the test runs, so a doc edit is judged without a rebuild
    let read = |path: &str| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let items = items();
    let asvs = setting(&items, "workflow.security_asvs_level");
    prose::assert_stated(&[
        (
            "core/spec/settings.md",
            &read("../core/spec/settings.md"),
            vec![format!(
                "`workflow.security_asvs_level` is an integer {}..{}, default {}",
                asvs["minimum"], asvs["maximum"], asvs["default"]
            )],
        ),
        (
            "ACCEPTANCE.md",
            &read("../parity/ACCEPTANCE.md"),
            vec![format!(
                "the STRIDE category is an enum of {} words",
                prose::word(gsd_security::kinds::CATEGORY.len())
            )],
        ),
    ]);
}
