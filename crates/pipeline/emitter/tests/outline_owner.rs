//! An enhancement of a kind no loaded declaration declares has no owner (ADR 0096).

use serde_json::Value;
use specforge_emitter::outline::{
    DependencyDepth, OutlineDetail, OutlineFormat, OutlineOptions, export,
};
use specforge_protocol_types::{
    EntityEnhancementDescriptor, ExtensionDeclaration, FieldDescriptor,
};

/// A fake, `@test/enhancer`, that adds a `risk` field to each of `kinds` and
/// declares a required shared field `owner`: no builtin declares either.
pub(crate) fn enhancer(kinds: &[&str]) -> ExtensionDeclaration {
    let mut enhancer = ExtensionDeclaration::default();
    enhancer.handshake.name = "@test/enhancer".into();
    enhancer.handshake.version = "1.0.0".into();
    enhancer.shared_fields = vec![FieldDescriptor {
        name: "owner".into(),
        field_type: "string".into(),
        required: true,
        ..Default::default()
    }];
    enhancer.enhancements = kinds
        .iter()
        .map(|kind| EntityEnhancementDescriptor {
            target_kind: kind.to_string(),
            fields: vec![FieldDescriptor {
                name: "risk".into(),
                field_type: "string".into(),
                ..Default::default()
            }],
            verify_kinds: None,
        })
        .collect();
    enhancer
}

fn outline_of_the_enhancer_alone(format: OutlineFormat) -> String {
    export(
        &[enhancer(&["module"])],
        &OutlineOptions {
            format,
            detail: OutlineDetail::All,
            deps: DependencyDepth::Full,
        },
    )
}

#[specforge_test_macros::test(requirement = "FEATURE-027")]
fn an_enhancement_of_a_kind_no_declaration_declares_has_no_owner() {
    let json: Value =
        serde_json::from_str(&outline_of_the_enhancer_alone(OutlineFormat::Json)).unwrap();
    let module = json["enhancements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["target_kind"] == "module")
        .expect("the enhancer enhances module");
    assert!(module["owner"].is_null(), "{module}");

    let markdown = outline_of_the_enhancer_alone(OutlineFormat::Markdown);
    assert!(
        markdown.contains("enhances module (no enabled extension declares it)"),
        "{markdown}"
    );
    let mermaid = outline_of_the_enhancer_alone(OutlineFormat::Mermaid);
    assert!(!mermaid.contains("-.->|\"enhances module\"|"), "{mermaid}");
}
