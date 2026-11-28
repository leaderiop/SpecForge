//! What a publish sends (`publish::Publication::of`), computed from the
//! LSP state without a client.

use specforge_lsp::LspState;
use specforge_lsp::publish::{FilePublication, Publication};
use specforge_project::testing::TestProject;
use specforge_project::{Buffer, CheckMode};
use specforge_test_macros::test as spec;
use std::path::Path;
use tower_lsp::lsp_types::{DiagnosticTag, Url};

/// A project of `files` with `extensions`, opened as the LSP opens it.
fn project(extensions: &[&str], files: &[(&str, &str)]) -> (TestProject, LspState) {
    let dir = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(extensions)
        .files(files);
    let mut state = LspState::new();
    state.set_session(dir.session());
    (dir, state)
}

/// The URI of `name` in `dir`.
fn uri(dir: &Path, name: &str) -> Url {
    Url::from_file_path(dir.join(name)).unwrap()
}

/// The codes a file is sent.
fn codes(file: Option<&FilePublication>) -> Vec<String> {
    file.map(|f| {
        f.diagnostics
            .iter()
            .filter_map(|d| match &d.code {
                Some(tower_lsp::lsp_types::NumberOrString::String(code)) => Some(code.clone()),
                _ => None,
            })
            .collect()
    })
    .unwrap_or_default()
}

/// `@gsd/core` and its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];

/// A file the project reports nothing about.
const CLEAN: &str = "milestone v1.0 \"M\" {\n}\n";

/// A phase of milestone `v1.0` that lists the missing requirement `ghost` (E003) on line 2, columns 16-21.
const GHOST: &str = "phase 01 \"A\" {\n  milestone v1.0\n  requirements [ghost]\n}\n";

#[spec(requirement = "FEATURE-059")]
fn each_diagnostic_goes_on_the_file_its_span_names() {
    let (dir, mut state) = project(GSD, &[("a.spec", GHOST), ("b.spec", CLEAN)]);
    let b = uri(dir.root(), "b.spec");
    state.open_document(&b, CLEAN, 1);
    let publication = Publication::of(&state, Some("b.spec"), &[]);
    let on_a = publication
        .files
        .get("a.spec")
        .expect("a.spec is published");
    let unresolved = on_a
        .diagnostics
        .iter()
        .find(|d| d.message.contains("ghost"))
        .unwrap_or_else(|| panic!("{:?}", on_a.diagnostics));
    assert_eq!(
        (
            unresolved.range.start.line,
            unresolved.range.start.character
        ),
        (2, 16),
        "the reference's token"
    );
    assert_eq!(on_a.placed.len(), on_a.diagnostics.len());
    // The edited document is a target even with nothing on it.
    assert!(codes(publication.files.get("b.spec")).is_empty());
    assert!(publication.files.contains_key("b.spec"));
}

/// Two phases that depend on each other (W061, a spanless cycle); their milestone is in `other.spec`.
const CYCLE: &str = "phase 01 \"A\" {\n  milestone v1.0\n  depends_on [02]\n}\nphase 02 \"B\" {\n  milestone v1.0\n  depends_on [01]\n}\n";

#[spec(requirement = "FEATURE-059")]
fn a_spanless_cycle_goes_on_the_first_entitys_block() {
    let (dir, mut state) = project(GSD, &[("cycle.spec", CYCLE), ("other.spec", CLEAN)]);
    let cycle = uri(dir.root(), "cycle.spec");
    let other = uri(dir.root(), "other.spec");
    state.open_document(&other, CLEAN, 1);
    let publication = Publication::of(&state, Some("other.spec"), &[]);
    let w061 = publication.files["cycle.spec"]
        .diagnostics
        .iter()
        .find(|d| d.code == Some(tower_lsp::lsp_types::NumberOrString::String("W061".into())))
        .expect("W061 on the cycle's file");
    let at = |r: &tower_lsp::lsp_types::Range| {
        (r.start.line, r.start.character, r.end.line, r.end.character)
    };
    assert_eq!(at(&w061.range), (0, 0, 3, 1), "phase 01's block");
    let related = w061.related_information.as_ref().expect("the others");
    assert_eq!(related.len(), 1);
    assert_eq!(related[0].location.uri, cycle);
    assert_eq!(
        at(&related[0].location.range),
        (4, 6, 4, 8),
        "phase 02's name"
    );
    // What code actions read back carries the placed span.
    let placed = publication.files["cycle.spec"]
        .placed
        .iter()
        .find(|d| d.code == "W061")
        .unwrap();
    assert!(placed.span.is_some());
}

#[spec(requirement = "FEATURE-059")]
fn a_diagnostic_about_nothing_goes_on_the_edited_document_else_the_anchor_else_the_first_open() {
    // No extension configured: I002, about no entity and no file.
    let (dir, mut state) = project(&[], &[("a.spec", "\n"), ("b.spec", "\n")]);
    let a = uri(dir.root(), "a.spec");
    let b = uri(dir.root(), "b.spec");
    state.open_document(&a, "\n", 1);
    state.open_document(&b, "\n", 1);
    let about_nothing = |publication: &Publication, file: &str| {
        codes(publication.files.get(file)).contains(&"I002".to_string())
    };

    // On the edited document.
    let publication = Publication::of(&state, Some("b.spec"), &[]);
    assert!(
        about_nothing(&publication, "b.spec"),
        "{:?}",
        publication.files
    );
    assert!(!about_nothing(&publication, "a.spec"));
    assert_eq!(publication.anchor.as_deref(), Some("b.spec"));
    state.publish(publication.clone());

    // With no edit: on the anchor while it is open.
    let publication = Publication::of(&state, None, &[]);
    assert!(about_nothing(&publication, "b.spec"));
    state.publish(publication.clone());

    // The anchor closed: on the first open document.
    state.close_document(&b);
    let publication = Publication::of(&state, None, &[]);
    assert!(
        about_nothing(&publication, "a.spec"),
        "{:?}",
        publication.files
    );
}

#[spec(requirement = "FEATURE-059")]
fn a_diagnostic_about_nothing_goes_on_none_of_a_nested_projects_documents() {
    // I002 again; `sub/` is a project of its own, so `sub/b.spec` is not one of this project's documents.
    let (dir, mut state) = project(
        &[],
        &[
            ("a.spec", "\n"),
            ("sub/specforge.json", r#"{"extensions":[]}"#),
            ("sub/b.spec", "\n"),
        ],
    );
    let a = uri(dir.root(), "a.spec");
    let b = uri(dir.root(), "sub/b.spec");
    state.open_document(&b, "\n", 1);
    let about_nothing = |publication: &Publication, file: &str| {
        codes(publication.files.get(file)).contains(&"I002".to_string())
    };

    // Edited, the anchor or the only open document: the nested one gets nothing.
    let publication = Publication::of(&state, Some("sub/b.spec"), &[]);
    assert!(
        !about_nothing(&publication, "sub/b.spec"),
        "{:?}",
        publication.files
    );
    assert_eq!(publication.anchor, None);
    let publication = Publication::of(&state, None, &[]);
    assert!(!about_nothing(&publication, "sub/b.spec"));

    // One of the project's own documents open: it goes there, even with the nested one edited.
    state.open_document(&a, "\n", 1);
    let publication = Publication::of(&state, Some("sub/b.spec"), &[]);
    assert!(
        about_nothing(&publication, "a.spec"),
        "{:?}",
        publication.files
    );
    assert!(!about_nothing(&publication, "sub/b.spec"));
}

#[spec(requirement = "FEATURE-059")]
fn a_publish_clears_files_whose_diagnostics_are_gone() {
    let fixed = "milestone v1.0 \"M\" {\n}\nphase 01 \"A\" {\n  milestone        v1.0\n  slug             \"a\"\n  goal             \"g\"\n  success_criteria [\"a\", \"b\"]\n}\n";
    let broken = fixed.replacen(
        "  success_criteria",
        "  requirements     [ghost]\n  success_criteria",
        1,
    );
    let (dir, mut state) = project(GSD, &[("a.spec", broken.as_str())]);
    let publication = Publication::of(&state, None, &[]);
    assert!(!codes(publication.files.get("a.spec")).is_empty());
    state.publish(publication.clone());
    assert!(!state.files().compile_diagnostics("a.spec").is_empty());

    // The reference is fixed: the file is sent an empty list, once.
    state.session_mut().unwrap().hold_with(
        &[Buffer::new(dir.root().join("a.spec"), fixed)],
        CheckMode::Full,
    );
    let publication = Publication::of(&state, None, &[]);
    let file = publication.files.get("a.spec").expect("a.spec is cleared");
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
    state.publish(publication.clone());
    assert!(state.files().compile_diagnostics("a.spec").is_empty());
    let publication = Publication::of(&state, None, &[]);
    assert!(
        !publication.files.contains_key("a.spec"),
        "a cleared file is not sent again"
    );
}

#[spec(requirement = "FEATURE-059")]
fn a_define_block_is_published_as_unnecessary() {
    let (_dir, state) = project(
        GSD,
        &[(
            "a.spec",
            format!("define widget {{\n  x \"y\"\n}}\n\n{GHOST}").as_str(),
        )],
    );
    let publication = Publication::of(&state, None, &[]);
    let file = &publication.files["a.spec"];
    let w143 = file
        .diagnostics
        .iter()
        .find(|d| d.code == Some(tower_lsp::lsp_types::NumberOrString::String("W143".into())))
        .unwrap_or_else(|| panic!("{:?}", file.diagnostics));
    assert_eq!(w143.tags, Some(vec![DiagnosticTag::UNNECESSARY]));
    assert!(
        file.diagnostics
            .iter()
            .filter(|d| d.code != w143.code)
            .all(|d| d.tags.is_none()),
        "{:?}",
        file.diagnostics
    );
}

// A third-party code links the page its extension's catalog documents it on (ADR 0286).
#[test]
fn a_third_party_code_links_its_declared_docs() {
    use specforge_extension_sdk::prelude::*;
    let runtime = specforge_wasm::testing::InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@sdk/greet", "1.0.0"));
        c.code("W901", |d| {
            d.title("Greeting missing")
                .explanation("Add a greeting.")
                .docs("https://greet.dev/codes#w901");
        });
        c.pass("report", |p| {
            p.phase("check")
                .run(|_: &PassInput| vec![PassDiagnostic::warning("W901", "no greeting")]);
        });
        c
    });
    let dir = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&["@sdk/greet"])
        .file("a.spec", CLEAN)
        .serving(runtime);
    let mut state = LspState::new();
    state.set_session(dir.session());
    // The finding has no span: it goes on the file just edited.
    let publication = Publication::of(&state, Some("a.spec"), &[]);
    let found = publication
        .files
        .values()
        .flat_map(|file| &file.diagnostics)
        .find(|d| matches!(&d.code, Some(tower_lsp::lsp_types::NumberOrString::String(c)) if c == "sdk.greet/W901"))
        .expect("the finding is published as sdk.greet/W901");
    let href = found.code_description.as_ref().map(|d| d.href.to_string());
    assert_eq!(href.as_deref(), Some("https://greet.dev/codes#w901"));
}
