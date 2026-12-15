use super::diff::{bumped, diff};
use super::*;
use specforge_emitter::{
    GraphProtocolSchema, SchemaEdgeType, SchemaEntityKind, SchemaExtensionInfo, SchemaField,
    SchemaVersion,
};
use specforge_protocol_types::FieldType;
use specforge_registry::PlainDisk;
use specforge_test::prelude::*;

fn sample_schema() -> GraphProtocolSchema {
    GraphProtocolSchema {
        schema_version: SchemaVersion::new(1, 2, 3),
        extensions: vec![SchemaExtensionInfo {
            name: specforge_common::remedy::Data("@gsd/core".to_string()),
            version: specforge_common::remedy::Data("1.0.0".to_string()),
        }],
        entity_kinds: vec![
            SchemaEntityKind {
                name: specforge_common::remedy::Data("requirement".to_string()),
                source_extension: specforge_common::remedy::Data("@gsd/core".to_string()),
                testable: true,
                dot_color: None,
                fields: vec![SchemaField {
                    name: specforge_common::remedy::Data("contract".to_string()),
                    field_type: FieldType::String,
                    required: false,
                    enum_values: None,
                    edge: None,
                    target_kind: None,
                    description: None,
                    default_value: None,
                    source_extension: specforge_common::remedy::Data("@gsd/core".to_string()),
                    members: Vec::new(),
                    target_kinds: Vec::new(),
                    minimum: None,
                    maximum: None,
                    ..Default::default()
                }],
            },
            SchemaEntityKind {
                name: specforge_common::remedy::Data("item".to_string()),
                source_extension: specforge_common::remedy::Data("@code/core".to_string()),
                testable: false,
                dot_color: None,
                fields: vec![],
            },
        ],
        edge_types: vec![SchemaEdgeType {
            label: specforge_common::remedy::Data("implements".to_string()),
            source_extension: specforge_common::remedy::Data("@gsd/core".to_string()),
            source_kinds: Some(vec![specforge_common::remedy::Data(
                "requirement".to_string(),
            )]),
            target_kinds: Some(vec![specforge_common::remedy::Data("item".to_string())]),
        }],
    }
}

fn optional_field(name: &str) -> SchemaField {
    SchemaField {
        name: specforge_common::remedy::Data(name.to_string()),
        field_type: FieldType::String,
        required: false,
        enum_values: None,
        edge: None,
        target_kind: None,
        description: None,
        default_value: None,
        source_extension: specforge_common::remedy::Data("@gsd/core".to_string()),
        members: Vec::new(),
        target_kinds: Vec::new(),
        minimum: None,
        maximum: None,
        ..Default::default()
    }
}

fn breaking(changes: &[SchemaChange]) -> bool {
    changes.iter().any(|c| c.bump() == Bump::Major)
}

fn additions(changes: &[SchemaChange]) -> bool {
    changes.iter().any(|c| c.bump() == Bump::Minor)
}

// ===========================================================================
// Every attribute is compared and classified (ADR 0067 D2)
// ===========================================================================

/// A schema holding every attribute a change can touch: two extensions, a
/// kind with a DOT colour and an enum field with a default and a description,
/// a field that writes an edge type, and an edge type with two ends each.
fn rich_schema() -> GraphProtocolSchema {
    let gsd = "@gsd/core".to_string();
    GraphProtocolSchema {
        schema_version: SchemaVersion::new(1, 2, 3),
        extensions: vec![
            SchemaExtensionInfo {
                name: specforge_common::remedy::Data(gsd.clone()),
                version: specforge_common::remedy::Data("1.0.0".to_string()),
            },
            SchemaExtensionInfo {
                name: specforge_common::remedy::Data("@code/core".to_string()),
                version: specforge_common::remedy::Data("1.0.0".to_string()),
            },
        ],
        entity_kinds: vec![
            SchemaEntityKind {
                name: specforge_common::remedy::Data("requirement".to_string()),
                source_extension: specforge_common::remedy::Data(gsd.clone()),
                testable: true,
                dot_color: Some("#111".to_string()),
                fields: vec![
                    SchemaField {
                        required: true,
                        ..optional_field("contract")
                    },
                    SchemaField {
                        field_type: FieldType::Enum,
                        enum_values: Some(vec![
                            specforge_common::remedy::Data("a".to_string()),
                            specforge_common::remedy::Data("b".to_string()),
                        ]),
                        description: Some("d".to_string()),
                        default_value: Some("a".to_string()),
                        ..optional_field("status")
                    },
                    SchemaField {
                        edge: Some(specforge_common::remedy::Data("OwnedBy".to_string())),
                        target_kind: Some(specforge_common::remedy::Data("person".to_string())),
                        ..optional_field("owner")
                    },
                ],
            },
            SchemaEntityKind {
                name: specforge_common::remedy::Data("item".to_string()),
                source_extension: specforge_common::remedy::Data("@code/core".to_string()),
                testable: false,
                dot_color: None,
                fields: vec![],
            },
        ],
        edge_types: vec![SchemaEdgeType {
            label: specforge_common::remedy::Data("E".to_string()),
            source_extension: specforge_common::remedy::Data(gsd),
            source_kinds: Some(vec![
                specforge_common::remedy::Data("requirement".to_string()),
                specforge_common::remedy::Data("item".to_string()),
            ]),
            target_kinds: Some(vec![
                specforge_common::remedy::Data("item".to_string()),
                specforge_common::remedy::Data("requirement".to_string()),
            ]),
        }],
    }
}

fn requirement(schema: &mut GraphProtocolSchema) -> &mut SchemaEntityKind {
    schema
        .entity_kinds
        .iter_mut()
        .find(|k| k.name == "requirement")
        .unwrap()
}

fn field<'a>(schema: &'a mut GraphProtocolSchema, name: &str) -> &'a mut SchemaField {
    requirement(schema)
        .fields
        .iter_mut()
        .find(|f| f.name == name)
        .unwrap()
}

mod admit;
mod attributes;
mod diff;
mod record;
mod version;
