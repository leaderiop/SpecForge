//! An entity's edge counts: the edges to and from other entities (ADR 0270).

use specforge_protocol_types::FieldDescriptor;

use super::{declaration, graph_of, registered};
use crate::snapshot::EntitySnapshot;

#[specforge_test_macros::test(requirement = "FEATURE-016")]
fn an_entitys_edge_counts_leave_out_an_edge_to_itself() {
    // `features` is declared: a field its kind does not declare links nothing (ADR 0093).
    let mut declared = declaration(&[("behavior", true, true)], false, vec![]);
    declared.entities[0].fields.push(FieldDescriptor {
        name: "features".into(),
        field_type: "reference_list".into(),
        target_kind: Some("behavior".into()),
        ..Default::default()
    });
    let registries = registered(declared);
    let source = "behavior loop \"Loop\" {\n  features [loop, other]\n}\n\n\
                  behavior other \"Other\" {\n}\n";
    let build = graph_of(source, &registries);
    let snapshot = EntitySnapshot::of(&build, &registries);
    let by_id = |id: &str| {
        snapshot
            .records()
            .iter()
            .find(|r| r.id == id)
            .expect("a record")
    };
    let passed = snapshot.pass_entities(&[]);
    assert_eq!(passed.len(), 2);
    for pass in &passed {
        let record = by_id(&pass.id);
        let degree = build.graph().degree(&pass.id);
        assert_eq!(record.incoming.total, degree.incoming, "{}", pass.id);
        assert_eq!(record.outgoing.total, degree.outgoing, "{}", pass.id);
        assert_eq!(
            pass.incoming_edge_count, record.incoming.total,
            "{}",
            pass.id
        );
        assert_eq!(
            pass.outgoing_edge_count, record.outgoing.total,
            "{}",
            pass.id
        );
        let typed = |counts: &crate::entity::EdgeCounts| counts.by_type.values().sum::<usize>();
        assert!(typed(&record.incoming) <= record.incoming.total);
        assert!(typed(&record.outgoing) <= record.outgoing.total);
    }
    let looped = by_id("loop");
    assert_eq!((looped.incoming.total, looped.outgoing.total), (0, 1));
    assert!(looped.linked.any, "a written self-reference keeps its link");
}
