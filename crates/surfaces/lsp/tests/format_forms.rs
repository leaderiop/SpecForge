//! A document is written in the field forms of its own project, found from its place.

use specforge_lsp::answers;
use specforge_project::RuntimeSource;
use specforge_test_macros::test as specforge_test;
use tempfile::TempDir;
use tower_lsp::lsp_types::{FormattingOptions, Url};

use crate::contracts::apply_edits;
use crate::served::Served;

/// A requirement whose enum `tier` is written quoted: the project's forms write it bare.
const TAGGED: &str = "requirement AUTH-01 \"B\" {\n  text     \"The system MUST x\"\n  category \"Auth\"\n  tier     \"v1\"\n}\n";
const GSD: &str = r#"{"extensions": ["@specforge/checks", "@gsd/core"]}"#;
const NONE: &str = r#"{"extensions": []}"#;

fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// `text` as the editor's formatting answer for `uri` rewrites it.
fn formatted(served: &Served, uri: &Url, text: &str) -> String {
    let options = FormattingOptions {
        tab_size: 2,
        insert_spaces: true,
        ..Default::default()
    };
    let answer = answers::formatting(
        &served.state(),
        &RuntimeSource::project(),
        uri,
        &options,
        None,
    )
    .expect("an open document");
    let edits = serde_json::to_value(&answer.edits).unwrap();
    apply_edits(text, edits.as_array().unwrap())
}

#[specforge_test(requirement = "FEATURE-061")]
fn a_nested_projects_document_is_written_in_its_own_projects_forms() {
    let dir = project(&[
        ("specforge.json", NONE),
        ("inner/specforge.json", GSD),
        ("inner/spec/a.spec", TAGGED),
    ]);
    let served = Served::at(dir).open(&["inner/spec/a.spec"]);
    let uri = served.uri("inner/spec/a.spec");
    let text = formatted(&served, &uri, TAGGED);
    assert!(text.contains("\n  tier     v1\n"), "{text}");
}

#[specforge_test(requirement = "FEATURE-061")]
fn a_document_formatted_before_its_project_opens_is_written_in_its_projects_forms() {
    let dir = project(&[("specforge.json", GSD), ("spec/a.spec", TAGGED)]);
    let served = Served::at(dir).restore(&[("spec/a.spec", TAGGED)]);
    let uri = served.uri("spec/a.spec");
    let text = formatted(&served, &uri, TAGGED);
    assert!(text.contains("\n  tier     v1\n"), "{text}");
}

#[specforge_test(requirement = "FEATURE-061")]
fn a_document_outside_any_project_is_written_with_no_forms() {
    let outside = project(&[("loose.spec", TAGGED)]);
    assert!(
        specforge_common::ProjectRoot::enclosing(outside.path()).is_none(),
        "a specforge.json at or above the temp root"
    );
    let dir = project(&[("specforge.json", GSD), ("spec/a.spec", TAGGED)]);
    let mut served = Served::at(dir).open(&["spec/a.spec"]);
    let uri = Url::from_file_path(outside.path().join("loose.spec")).unwrap();
    served.open_document(&uri, TAGGED);
    assert_eq!(formatted(&served, &uri, TAGGED), TAGGED);
}

#[specforge_test(requirement = "FEATURE-061")]
fn a_document_of_another_project_is_written_in_that_projects_forms() {
    let dir = project(&[
        ("specforge.json", NONE),
        ("spec/ob.spec", TAGGED),
        ("inner/specforge.json", GSD),
    ]);
    let mut served = Served::at(dir).open_in("inner", &[]);
    let uri = served.uri("spec/ob.spec");
    served.open_document(&uri, TAGGED);
    assert_eq!(formatted(&served, &uri, TAGGED), TAGGED);
}
