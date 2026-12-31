//! The field forms a document is written in are its own project's, found from its place (ADR 0147 D6).

use super::*;
use specforge_project::{Environment, RuntimeSource, SharedRuntime};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A requirement whose enum field `tier` is written as a string; under [`GSD`] it is written bare.
const TAGGED: &str =
    "requirement PARSE-01 \"P\" {\n  text \"The system parses\"\n  tier \"v1\"\n}\n";
const BARE: &str = "requirement PARSE-01 \"P\" {\n  text \"The system parses\"\n  tier v1\n}\n";
/// `@gsd/core`, which declares `requirement`, with `@specforge/checks`, the peer it requires.
const GSD: &str = r#"{"extensions": ["@specforge/checks", "@gsd/core"]}"#;

/// A source that loads into one runtime and counts its loads.
fn counting() -> (RuntimeSource, Arc<AtomicUsize>) {
    let loads = Arc::new(AtomicUsize::new(0));
    let runtime: SharedRuntime = Arc::new(specforge_component::ComponentRuntime::new());
    let count = Arc::clone(&loads);
    let source = RuntimeSource::Build(Arc::new(move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        Arc::clone(&runtime)
    }));
    (source, loads)
}

fn gsd_project() -> tempfile::TempDir {
    project_with(GSD, &[("spec/a.spec", TAGGED)])
}

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn a_document_of_the_lent_project_is_written_in_its_forms_and_loads_nothing() {
    let dir = gsd_project();
    let root = ProjectRoot::of(dir.path()).unwrap();
    let (source, loads) = counting();
    let env = Environment::load(
        &root,
        Some(Arc::new(specforge_component::ComponentRuntime::new())),
    );
    let file = dir.path().join("spec/a.spec");
    let formatted = document(
        Place::File(&file),
        TAGGED,
        None,
        None,
        &Forms::lending(&env, source),
    );
    assert_eq!(formatted.formatted, BARE);
    assert_eq!(loads.load(Ordering::SeqCst), 0);
}

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn another_projects_documents_load_its_forms_once_per_run() {
    let dir = project_with(
        r#"{"extensions": []}"#,
        &[
            ("inner/specforge.json", GSD),
            ("inner/spec/a.spec", TAGGED),
            ("inner/spec/b.spec", TAGGED),
        ],
    );
    let root = ProjectRoot::of(dir.path()).unwrap();
    let env = Environment::load(&root, None);
    let (source, loads) = counting();
    let outcome = run(&Request {
        root: &root,
        paths: &[dir.path().join("inner")],
        mode: Mode::Check,
        caller: crate::testing::caller(),
        forms: Forms::lending(&env, source),
    });
    assert_eq!(outcome.changes.len(), 2, "{:?}", outcome.changes);
    assert!(outcome.changes.iter().all(|c| c.after == BARE));
    assert_eq!(loads.load(Ordering::SeqCst), 1);
}

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn a_document_outside_any_project_is_written_as_it_is() {
    let held = gsd_project();
    let env = Environment::load(&ProjectRoot::of(held.path()).unwrap(), None);
    let outside = tempfile::TempDir::new().unwrap();
    assert!(ProjectRoot::enclosing(outside.path()).is_none());
    let file = outside.path().join("loose.spec");
    let (source, loads) = counting();
    let formatted = document(
        Place::File(&file),
        TAGGED,
        None,
        None,
        &Forms::lending(&env, source),
    );
    assert_eq!(formatted.formatted, TAGGED);
    assert_eq!(loads.load(Ordering::SeqCst), 0);
}

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn an_environment_with_no_project_root_lends_nothing() {
    let dir = gsd_project();
    let file = dir.path().join("spec/a.spec");
    let env = Environment::empty();
    let forms = Forms::lending(&env, RuntimeSource::Fixed(None));
    let formatted = document(Place::File(&file), TAGGED, None, None, &forms);
    assert_eq!(formatted.formatted, TAGGED);
}

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn stdin_text_is_written_in_the_forms_of_its_project() {
    let dir = gsd_project();
    let (source, loads) = counting();
    let forms = Forms::loading(source);
    let place = Place::InProject {
        root: dir.path(),
        dir: &dir.path().join("spec"),
    };
    assert_eq!(document(place, TAGGED, None, None, &forms).formatted, BARE);
    assert_eq!(loads.load(Ordering::SeqCst), 1);

    let loose = tempfile::TempDir::new().unwrap();
    let place = Place::InProject {
        root: loose.path(),
        dir: loose.path(),
    };
    assert_eq!(
        document(place, TAGGED, None, None, &forms).formatted,
        TAGGED
    );
}
