//! `specforge context <route> <subject>` (ADR 0356) with a route no loaded extension declares.

use crate::support::{Cli, TestProject};
use specforge_ops::testing::specs;

/// The refusal of `context acme/reader PARSE-01` on a project loading `extensions` and holding `PARSE-01` (an
/// unknown subject is refused as E003 before any route is looked up).
fn refusal(extensions: &[&str]) -> serde_json::Value {
    let project = TestProject::new()
        .enabling(extensions)
        .file("app.spec", specs::REQUIREMENTS);
    let error = Cli::on(&project)
        .run(&["context", "acme/reader", "PARSE-01"])
        .exits(1)
        .json();
    assert_eq!(error["code"], "unknown_route", "{error}");
    error
}

#[test]
fn a_context_route_no_extension_declares_is_refused() {
    // `@code/core` declares no context route at all; `@gsd/core` declares some, and the refusal lists them.
    let none = refusal(&["@code/core"]);
    let gsd = refusal(&specs::GSD);

    assert!(
        none["error"]
            .as_str()
            .unwrap()
            .contains("no loaded extension declares a context route"),
        "{none}"
    );
    assert!(
        gsd["error"].as_str().unwrap().contains("(available: gsd/"),
        "{gsd}"
    );
}
