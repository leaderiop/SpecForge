//! The outline prints a rule's code as a diagnostic does (ADR 0286).

use serde_json::Value;
use specforge_common::remedy::Reader;
use specforge_emitter::outline::{
    DependencyDepth, OutlineDetail, OutlineFormat, OutlineOptions, export,
};
use specforge_protocol_types::{ExtensionDeclaration, ValidationRuleDescriptor};

fn rules(declaration: ExtensionDeclaration) -> Value {
    let outline = export(
        &[declaration],
        &OutlineOptions {
            format: OutlineFormat::Json,
            detail: OutlineDetail::All,
            deps: DependencyDepth::Full,
        },
        Reader::Program,
    );
    let outline: Value = serde_json::from_str(&outline).unwrap();
    outline["extensions"][0]["validation_rules"].clone()
}

/// A declaration named `name` with one rule, W176 (a code `@specforge/checks` owns).
fn declaring_w176(name: &str) -> ExtensionDeclaration {
    let mut declaration = ExtensionDeclaration::default();
    declaration.handshake.name = name.into();
    declaration.handshake.version = "1.0.0".into();
    declaration.validation_rules = vec![ValidationRuleDescriptor {
        code: "W176".into(),
        message_template: "{id} is too large to check".into(),
        check: "judged".into(),
        ..Default::default()
    }];
    declaration
}

#[test]
fn a_third_party_rule_code_is_qualified_and_a_first_party_one_is_bare() {
    assert_eq!(
        rules(declaring_w176("@acme/lint"))[0]["code"],
        "acme.lint/W176"
    );
    assert_eq!(
        rules(declaring_w176("@specforge/checks"))[0]["code"],
        "W176"
    );
}
