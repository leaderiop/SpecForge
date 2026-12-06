//! The starter `@gsd/core` declares for `specforge init` (ADR 0394 D10): held to the `project` kind, with no binary.
//! The CLI suite's `starter` module writes it with `init` and checks it.

#[allow(
    dead_code,
    reason = "each test crate that includes this module uses some of it"
)]
mod common;

use common::{field_of, fields_of};

/// The first word of each line that opens a declaration (column 0, not a comment or a closing brace).
fn declarations(template: &str) -> Vec<&str> {
    template
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with(char::is_whitespace))
        .filter(|l| !l.starts_with("//") && !l.starts_with('}'))
        .map(|l| l.split_whitespace().next().expect("a word"))
        .collect()
}

#[test]
fn the_starter_holds_every_required_project_field() {
    let template = gsd_core::build()
        .meta
        .starter_template
        .expect("@gsd/core declares a starter template");
    assert!(template.contains("spec \"{project}\""), "{template}");
    assert!(template.contains("version \"{version}\""), "{template}");
    // The spec block and one project; no phase, so no requirement waits for one.
    assert_eq!(declarations(&template), ["spec", "project"], "{template}");
    let project = &template[template.find("\nproject ").expect("a project entity")..];
    let named: Vec<&str> = project
        .lines()
        .filter_map(|l| l.strip_prefix("  ")?.split_whitespace().next())
        .collect();
    let required: Vec<String> = fields_of("project")
        .into_iter()
        .filter(|f| field_of("project", f)["required"] == true)
        .collect();
    assert_eq!(
        required,
        ["name", "what", "core_value", "context", "constraints"]
    );
    for field in &required {
        assert!(
            named.contains(&field.as_str()),
            "project.{field}: {template}"
        );
    }
}
