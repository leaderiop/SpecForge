//! What `init` checks and lays out of its starter: the registry build of the extensions it enables
//! decides the starter's spec ID and the forms of its values (ADR 0189).

use std::path::Path;
use std::sync::Arc;

use specforge_extension_sdk::prelude::*;
use specforge_ops::authoring::init::{self, InitField};
use specforge_ops::{OpErrorKind, Refusal};
use specforge_parser::FieldValue;
use specforge_wasm::testing::InProcessRuntime;
use tempfile::TempDir;

use crate::writes::files_under;

const TPL: &[u8] = b"\0asm in-process @x/tpl 1.0.0";
const STEPS: &[u8] = b"\0asm in-process @x/steps 1.0.0";

/// `@x/tpl`: a `widget` kind whose `category` is an identifier, and a starter that writes one.
fn runtime() -> InProcessRuntime {
    InProcessRuntime::new().binary(TPL, tpl)
}

fn tpl() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@x/tpl", "1.0.0"));
    c.kind("widget", |k| {
        k.field("category", |f| {
            f.field_type(FieldType::Identifier);
        });
    });
    c.starter_template(
        "spec \"{project}\" {\n  version \"{version}\"\n}\n\nwidget sample \"Sample\" {\n  category \"auth\"\n}\n",
    );
    c
}

/// `@x/steps`: a `guide` kind whose `steps` is a string list, and a starter that writes two steps.
fn steps_runtime() -> InProcessRuntime {
    InProcessRuntime::new().binary(STEPS, || {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@x/steps", "1.0.0"));
        c.kind("guide", |k| {
            k.field("steps", |f| {
                f.field_type(FieldType::StringList);
            });
        });
        c.starter_template(
            "spec \"{project}\" {\n  version \"{version}\"\n}\n\nguide onboarding \"Onboarding\" {\n  steps [\"Install the CLI\", \"Sign in with credentials\"]\n}\n",
        );
        c
    })
}

fn init_with(
    dir: &Path,
    name: Option<&str>,
    extensions: &[String],
    runtime: &dyn specforge_wasm::WasmRuntime,
) -> Result<init::Outcome, Refusal<InitField>> {
    init::init(
        &init::Request {
            dir,
            name,
            version: init::DEFAULT_VERSION,
            spec_root: Some(init::SPEC_ROOT),
            extensions,
            caller: specforge_ops::testing::caller(),
        },
        runtime,
    )
}

fn refused_about_the_name(result: Result<init::Outcome, Refusal<InitField>>, dir: &Path) {
    let refusal = result.unwrap_err();
    assert_eq!(refusal.error.code, init::INVALID_NAME);
    assert_eq!(refusal.error.kind, OpErrorKind::InvalidInput);
    assert_eq!(refusal.subject, Some(InitField::Name));
    assert!(
        refusal.error.message.contains("reserved"),
        "{}",
        refusal.error.message
    );
    assert!(files_under(dir).is_empty(), "nothing was written");
}

#[specforge_test_macros::test(requirement = "FEATURE-106")]
fn init_refuses_a_name_a_kind_it_enables_reserves() {
    let scratch = TempDir::new().unwrap();
    let runtime = specforge_project::testing::component_runtime();
    let gsd = vec!["@gsd/core".to_string(), "@specforge/checks".to_string()];
    let dir = scratch.path().join("a");
    refused_about_the_name(init_with(&dir, Some("phase"), &gsd, &*runtime), &dir);
    let dir = scratch.path().join("milestone");
    refused_about_the_name(init_with(&dir, None, &gsd, &*runtime), &dir);
}

#[specforge_test_macros::test(requirement = "FEATURE-106")]
fn init_refuses_a_structural_keyword_as_the_starter_id_whatever_it_enables() {
    let scratch = TempDir::new().unwrap();
    let runtime = specforge_project::testing::component_runtime();
    for name in ["spec", "use", "defaults"] {
        let dir = scratch.path().join(name);
        refused_about_the_name(init_with(&dir, Some(name), &[], &*runtime), &dir);
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-106")]
fn init_refuses_a_name_a_local_extensions_kind_reserves() {
    let scratch = TempDir::new().unwrap();
    let wasm = scratch.path().join("tpl.wasm");
    std::fs::write(&wasm, TPL).unwrap();
    let dir = scratch.path().join("demo");
    refused_about_the_name(
        init_with(
            &dir,
            Some("widget"),
            &[wasm.display().to_string()],
            &runtime(),
        ),
        &dir,
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-106")]
fn init_writes_a_templates_values_in_their_fields_forms() {
    let scratch = TempDir::new().unwrap();
    let wasm = scratch.path().join("tpl.wasm");
    std::fs::write(&wasm, TPL).unwrap();
    let dir = scratch.path().join("demo");

    init_with(
        &dir,
        Some("demo"),
        &[wasm.display().to_string()],
        &runtime(),
    )
    .unwrap();

    let starter = std::fs::read_to_string(dir.join("spec/hello.spec")).unwrap();
    assert!(starter.contains("category auth"), "{starter}");
    assert!(!starter.contains("category \"auth\""), "{starter}");
}

#[specforge_test_macros::test(requirement = "FEATURE-106")]
fn a_starters_list_field_reads_back_as_a_list_of_its_items() {
    let scratch = TempDir::new().unwrap();
    let wasm = scratch.path().join("steps.wasm");
    std::fs::write(&wasm, STEPS).unwrap();
    let dir = scratch.path().join("demo");
    init_with(
        &dir,
        Some("demo"),
        &[wasm.display().to_string()],
        &steps_runtime(),
    )
    .unwrap();

    let starter = std::fs::read_to_string(dir.join("spec/hello.spec")).unwrap();
    assert!(
        starter.contains(&format!("version \"{}\"", init::DEFAULT_VERSION)),
        "{starter}"
    );
    assert!(!starter.contains("{version}"), "{starter}");

    let compiled = specforge_project::testing::compile_at(&dir, Some(Arc::new(steps_runtime())));
    let guide = compiled
        .graph()
        .node("onboarding")
        .unwrap_or_else(|| panic!("no guide in {starter}"));
    let Some(FieldValue::List(items)) = guide.fields.entry("steps").map(|e| &e.value) else {
        panic!("steps is no list: {:?}\n{starter}", guide.fields);
    };
    let steps: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(
        steps,
        ["Install the CLI", "Sign in with credentials"],
        "{starter}"
    );
    assert!(steps.iter().all(|s| !s.contains('\n')), "{steps:?}");
    let all = compiled.diagnostics();
    assert!(!all.iter().any(|d| d.code == "W159"), "{all:?}");
}

#[specforge_test_macros::test(requirement = "FEATURE-106")]
fn the_first_listed_extension_with_a_starter_writes_it() {
    let scratch = TempDir::new().unwrap();
    let (tpl_wasm, steps_wasm) = (
        scratch.path().join("tpl.wasm"),
        scratch.path().join("steps.wasm"),
    );
    std::fs::write(&tpl_wasm, TPL).unwrap();
    std::fs::write(&steps_wasm, STEPS).unwrap();
    let both = steps_runtime().binary(TPL, tpl);
    let (tpl_wasm, steps_wasm) = (
        tpl_wasm.display().to_string(),
        steps_wasm.display().to_string(),
    );
    for (at, order, written, not_written) in [
        (
            "a",
            [&tpl_wasm, &steps_wasm],
            "widget sample",
            "guide onboarding",
        ),
        (
            "b",
            [&steps_wasm, &tpl_wasm],
            "guide onboarding",
            "widget sample",
        ),
    ] {
        let dir = scratch.path().join(at).join("demo");
        let listed: Vec<String> = order.iter().map(|path| path.to_string()).collect();
        init_with(&dir, Some("demo"), &listed, &both).unwrap();
        let starter = std::fs::read_to_string(dir.join("spec/hello.spec")).unwrap();
        assert!(starter.contains(written), "{listed:?}: {starter}");
        assert!(!starter.contains(not_written), "{listed:?}: {starter}");
    }
}
