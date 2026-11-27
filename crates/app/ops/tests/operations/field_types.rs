//! Field values checked against the type their extension declares:
//! `specforge check` reports values that can't be that type (E061), and
//! `specforge export` carries the coerced value.

use super::compiled_support::{TestProject, check_document, checked, exported, specs};
use crate::vocabulary::{VOCABULARY, vocabulary};
use serde_json::Value;
use specforge_ops::analysis::check::CheckOptions;
use specforge_project::CompiledProject;
use specforge_test_macros::test as specforge_test;

/// A project on the in-process `@test/vocabulary` fake, `spec` as its one file under `spec/`.
fn vocabulary_project(spec: &str) -> (TestProject, CompiledProject) {
    let project = TestProject::new()
        .enabling(VOCABULARY)
        .config(|c| c["spec_root"] = "spec".into())
        .file("spec/main.spec", spec)
        .serving(vocabulary());
    let compiled = project.compile();
    (project, compiled)
}

/// A project on `@gsd/core` (and `@specforge/checks`, its peer), `spec` as its one file under `spec/`.
fn gsd_project(spec: &str) -> (TestProject, CompiledProject) {
    let project = TestProject::new()
        .enabling(&specs::GSD)
        .config(|c| c["spec_root"] = "spec".into())
        .file("spec/main.spec", spec);
    let compiled = project.compile();
    (project, compiled)
}

/// `specforge check --format=json`: whether it passes (exit 0) and the diagnostics, less W159: these tests write
/// values in the forms the build coerces, which W159 reports as written (ADR 0234).
fn check(compiled: &CompiledProject) -> (bool, Vec<Value>) {
    let ok = checked(compiled, CheckOptions::default()).ok();
    let mut found = check_document(compiled, CheckOptions::default());
    found.retain(|d| d["code"] != "W159");
    (ok, found)
}

/// The exported fields of entity `id`.
fn exported_fields(compiled: &CompiledProject, id: &str) -> Value {
    let export = exported(compiled);
    export["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == id)
        .unwrap_or_else(|| panic!("no node '{id}' in {export}"))["fields"]
        .clone()
}

const FAILURE_MODE_FIELDS: &str = r#"cause "disk full"
  effect "writes fail"
  severity high"#;

#[specforge_test(requirement = "FEATURE-018")]
fn a_single_string_on_a_string_list_field_is_exported_as_a_list() {
    let (_project, compiled) = vocabulary_project(
        r#"decision d1 "D" {
  status accepted
  context "c"
  decision "x"
  consequences "just a string"
}
"#,
    );

    let (code, diags) = check(&compiled);
    assert_eq!(diags, Vec::<serde_json::Value>::new());
    assert!(code);
    assert_eq!(
        exported_fields(&compiled, "d1")["consequences"],
        serde_json::json!(["just a string"])
    );
}

#[specforge_test(requirement = "FEATURE-018")]
fn a_single_reference_on_a_reference_list_field_links_like_a_list() {
    // `@gsd/core` declares `phase.depends_on` a reference list to `phase`.
    let (_project, compiled) = gsd_project(
        r#"milestone v1 "First release" {
}
phase 01 "Base" {
  milestone        v1
  slug             "base"
  goal             "The base lands first"
  success_criteria ["The base builds", "The base is tested"]
}
phase 02 "Top" {
  milestone        v1
  slug             "top"
  goal             "The top lands on the base"
  depends_on       01
  success_criteria ["The top builds", "The top is tested"]
}
"#,
    );

    let (code, diags) = check(&compiled);
    assert_eq!(diags, Vec::<serde_json::Value>::new());
    assert!(code);
    assert_eq!(
        exported_fields(&compiled, "v1/02")["depends_on"],
        serde_json::json!(["01"])
    );

    // The single reference is an edge, exactly as `depends_on [01]` is.
    let export = exported(&compiled);
    let edges: Vec<(String, String, String)> = export["edges"]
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
    assert!(
        edges.contains(&("v1/02".into(), "v1/01".into(), "depends_on".into())),
        "{edges:?}"
    );
}

#[specforge_test(requirement = "FEATURE-018")]
fn a_value_that_is_not_an_integer_on_an_integer_field_is_an_error() {
    let (_project, compiled) = vocabulary_project(&format!(
        r#"failure_mode fm1 "F" {{
  {FAILURE_MODE_FIELDS}
  rpn "abc"
}}
"#
    ));

    let (code, diags) = check(&compiled);
    assert!(!code, "{diags:?}");
    assert_eq!(diags.len(), 1, "{diags:?}");
    let diag = &diags[0];
    assert_eq!(diag["code"], "E061");
    assert_eq!(diag["severity"], "Error");
    assert_eq!(
        diag["message"],
        "field 'rpn' of failure_mode 'fm1' is declared integer, but was given \"abc\""
    );
    // The span is the value's, not the entity's.
    assert_eq!(diag["span"]["start_line"], 5);
    assert_eq!(diag["span"]["start_col"], 7);
    assert_eq!(diag["span"]["end_line"], 5);
}

#[specforge_test(requirement = "FEATURE-018")]
fn a_quoted_integer_on_an_integer_field_is_exported_as_a_number() {
    let (_project, compiled) = vocabulary_project(&format!(
        r#"failure_mode fm1 "F" {{
  {FAILURE_MODE_FIELDS}
  rpn "12"
}}
failure_mode fm2 "G" {{
  {FAILURE_MODE_FIELDS}
  rpn 40
}}
"#
    ));

    let (code, diags) = check(&compiled);
    assert_eq!(diags, Vec::<serde_json::Value>::new());
    assert!(code);
    assert_eq!(
        exported_fields(&compiled, "fm1")["rpn"],
        serde_json::json!(12)
    );
    assert_eq!(
        exported_fields(&compiled, "fm2")["rpn"],
        serde_json::json!(40)
    );
}

#[specforge_test(requirement = "FEATURE-018")]
fn a_list_on_a_string_field_is_an_error() {
    let (_project, compiled) = vocabulary_project(
        r#"decision d1 "D" {
  status accepted
  context ["one", "two"]
  decision "x"
}
"#,
    );

    let (code, diags) = check(&compiled);
    assert!(!code, "{diags:?}");
    let e061: Vec<_> = diags.iter().filter(|d| d["code"] == "E061").collect();
    assert_eq!(e061.len(), 1, "{diags:?}");
    assert_eq!(
        e061[0]["message"],
        "field 'context' of decision 'd1' is declared string, but was given a list"
    );
    assert_eq!(e061[0]["span"]["start_line"], 3);
}

#[specforge_test(requirement = "FEATURE-018")]
fn a_single_integer_or_a_mixed_list_on_a_list_field_is_exported_as_a_list() {
    let (_project, compiled) = vocabulary_project(
        r#"decision d1 "D" {
  status accepted
  context "c"
  decision "x"
  consequences 5
}
decision d2 "E" {
  status accepted
  context "c"
  decision "x"
  consequences ["a", 7]
}
"#,
    );

    let (code, diags) = check(&compiled);
    assert_eq!(diags, Vec::<serde_json::Value>::new());
    assert!(code);
    assert_eq!(
        exported_fields(&compiled, "d1")["consequences"],
        serde_json::json!(["5"])
    );
    assert_eq!(
        exported_fields(&compiled, "d2")["consequences"],
        serde_json::json!(["a", "7"])
    );
}

// -- the field vocabularies --

/// One entity of each `@gsd/core` kind with a writable vocabulary, each such field written with a value outside it
/// (six of them).
const OFF_VOCABULARY: &str = r#"requirement REQ-01 "R" {
  text     "t"
  category "Core"
  tier     v3
  shapes   [numbers]
}

milestone v1 "M" {
}

phase 01 "P" {
  milestone        v1
  slug             "p"
  goal             "g"
  mode             fast
  requirements     [REQ-01]
  success_criteria ["a", "b"]
}

decision decn "D" {
  text          "t"
  origin        chat
  outcome       bad
  reversibility never
}
"#;

/// The `field/entity` of an E061 message: `field 'tier' of requirement 'r' is
/// declared enum (...), but was given ...` is `tier/r`.
fn refused_field(message: &str) -> String {
    let mut quoted = message.split('\'').skip(1).step_by(2);
    let field = quoted.next().unwrap();
    let id = quoted.next().unwrap();
    format!("{field}/{id}")
}

#[specforge_test(requirement = "FEATURE-018")]
fn every_vocabulary_refuses_a_value_outside_it() {
    let (_project, compiled) = gsd_project(OFF_VOCABULARY);

    let (code, diags) = check(&compiled);
    assert!(!code, "{diags:?}");
    let mut refused: Vec<String> = diags
        .iter()
        .filter(|d| d["code"] == "E061")
        .map(|d| refused_field(d["message"].as_str().unwrap()))
        .collect();
    refused.sort();
    let mut expected: Vec<String> = [
        "tier/REQ-01",
        "shapes/REQ-01",
        "mode/v1/01",
        "origin/decn",
        "outcome/decn",
        "reversibility/decn",
    ]
    .map(String::from)
    .to_vec();
    expected.sort();
    assert_eq!(refused, expected, "{diags:?}");
}

#[specforge_test(requirement = "FEATURE-018")]
fn an_off_vocabulary_value_suggests_the_closest_value() {
    let (_project, compiled) = gsd_project(
        "requirement REQ-01 \"R\" {\n  text \"t\"\n  category \"Core\"\n  tier out_of_scop\n}\n",
    );

    let (code, diags) = check(&compiled);
    assert!(!code, "{diags:?}");
    let e061: Vec<_> = diags.iter().filter(|d| d["code"] == "E061").collect();
    assert_eq!(e061.len(), 1, "{diags:?}");
    assert_eq!(
        e061[0]["message"],
        "field 'tier' of requirement 'REQ-01' is declared enum (v1, v2, out_of_scope), but was given out_of_scop"
    );
    assert_eq!(e061[0]["suggestion"], "did you mean 'out_of_scope'?");
}
