//! An enhancement's fields are its declaring extension's (ADR 0096): trace does not expect them, the model names
//! their extension. Over two in-process fakes: `@test/plan` declares `module` (with its own `features`), and
//! `@test/design` declares `port` and enhances `module` with `ports` and `ports_defined`.

use serde_json::Value;
use specforge_emitter::model::{FieldLevel, ModelFormat, ModelOptions};
use specforge_extension_sdk::prelude::*;
use specforge_ops::read::model::model;
use specforge_ops::view::ProjectView;
use specforge_test_macros::test as specforge_test;
use specforge_wasm::testing::InProcessRuntime;

use super::compiled_support::trace_document;

const DIRECTION: Vocabulary = Vocabulary::new(&["inbound", "outbound"]);

/// `@test/plan` (module, feature) and `@test/design` (port, and the enhancement of `module`), served in process.
fn plan_and_design() -> InProcessRuntime {
    InProcessRuntime::new()
        .with(|| {
            let mut c = ContributionsBuilder::new(ExtensionMeta::new("@test/plan", "1.0.0"));
            c.kind("Feature", |k| {
                k.keyword("feature");
            });
            c.kind("Module", |k| {
                k.keyword("module");
                k.field("features", |f| {
                    f.field_type(FieldType::ReferenceList)
                        .target_kind("feature");
                });
            });
            c
        })
        .with(|| {
            let mut c = ContributionsBuilder::new(ExtensionMeta::new("@test/design", "1.0.0"));
            c.peer("@test/plan", "^1.0");
            c.kind("Port", |k| {
                k.keyword("port");
                k.field("direction", |f| {
                    f.vocabulary(&DIRECTION).required();
                });
            });
            c.enhance("module", |e| {
                for name in ["ports", "ports_defined"] {
                    e.field(name, |f| {
                        f.field_type(FieldType::ReferenceList).target_kind("port");
                    });
                }
            });
            c
        })
}

fn compiled() -> crate::navigate::Compiled {
    crate::vocabulary::compile_on(
        plan_and_design(),
        &["@test/plan", "@test/design"],
        &[(
            "main.spec",
            "module core_mod \"Core\" {\n}\nport store \"S\" {\n  direction outbound\n}\n",
        )],
    )
}

#[specforge_test(requirement = "FEATURE-130")]
fn trace_does_not_expect_the_fields_another_extension_adds() {
    let compiled = compiled();
    let document = trace_document(&compiled.project, "core_mod");
    let missing: Vec<&str> = document["missing"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["edge_label"].as_str().unwrap())
        .collect();
    assert_eq!(missing, ["features"], "{document}");
}

#[specforge_test(requirement = "FEATURE-060")]
fn the_model_names_the_extension_that_added_a_field() {
    let compiled = compiled();
    let options = ModelOptions {
        format: ModelFormat::Json,
        fields: FieldLevel::All,
        ..ModelOptions::default()
    };
    let outcome = model(&ProjectView::of(&compiled.project), &options).expect("no refusal");
    let json: Value =
        serde_json::from_str(&outcome.into_value_and_notices().0).expect("the json model parses");
    let module = json["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "module")
        .expect("the module kind");
    for name in ["ports", "ports_defined"] {
        let field = module["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .unwrap_or_else(|| panic!("module.{name}: {module}"));
        assert_eq!(field["contributed_by"], "@test/design", "{field}");
    }
    assert_eq!(
        module["enhanced_by"],
        serde_json::json!(["@test/design"]),
        "{module}"
    );
}
