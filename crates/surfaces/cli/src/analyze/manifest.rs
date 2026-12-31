//! `analyze` prints a finding spanned in `specforge.json` as `check` prints one: its snippet, its help, and the
//! file's secret masked. No pass that ships spans a finding there, so one of a test extension does.

use std::sync::Arc;

use specforge_extension_sdk::prelude::*;
use specforge_ops::analysis::analyze::{AnalyzeOptions, analyze};
use specforge_ops::view::ProjectView;
use specforge_project::CompiledProject;
use specforge_protocol_types::PassSpan;
use specforge_test_macros::test as specforge_test;
use specforge_wasm::testing::InProcessRuntime;

use crate::terminal::{Facts, Terminal};

const EXT: &str = "@test/manifest";

const CONFIG: &str = r#"{
  "name": "p",
  "version": "0.1.0",
  "extensions": ["@test/manifest"],
  "settings": {
    "@test/manifest": { "api_key": "sk-live-0123456789" }
  }
}"#;

/// `@test/manifest`, whose pass finds the `api_key` member of the project's settings.
fn finding() -> InProcessRuntime {
    InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
        c.code("W951", |d| {
            d.title("A key in the manifest").explanation("A key.");
        });
        c.pass("keys", |p| {
            p.run(|_: &PassInput| {
                let span = PassSpan {
                    file: "specforge.json".into(),
                    start_line: 6,
                    start_col: 25,
                    end_line: 6,
                    end_col: 34,
                };
                vec![
                    PassDiagnostic::warning("W951", "a key stands in the manifest")
                        .with_span(span)
                        .with_suggestion("keep it out of the file"),
                ]
            });
        });
        c
    })
}

#[specforge_test(requirement = "FEATURE-017")]
fn a_finding_in_the_manifest_is_printed_with_its_snippet_and_help() {
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(dir.path().join("specforge.json"), CONFIG).unwrap();
    specforge_installed::testing::install(dir.path(), &finding(), &[EXT]);
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let project = CompiledProject::compile(&root, Some(Arc::new(finding())));
    let outcome = analyze(&ProjectView::of(&project), &AnalyzeOptions::default()).unwrap();
    let (terminal, capture) = Terminal::captured("", Facts::PIPED);
    super::human(&outcome, &project, &terminal);
    let out = capture.stdout();
    assert!(out.contains("a key stands in the manifest"), "{out}");
    assert!(!out.contains("Unable to fetch source"), "{out}");
    assert!(out.contains("specforge.json:6:25"), "{out}");
    let snippet = out.lines().find(|l| l.contains(r#""api_key": "#));
    assert!(snippet.is_some_and(|l| l.contains("****")), "{out}");
    assert!(!out.contains("sk-live-0123456789"), "{out}");
    assert!(out.contains("keep it out of the file"), "{out}");
}
