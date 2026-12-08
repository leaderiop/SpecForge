//! `FieldForms::reading`: how a (kind, field) reads, the one answer every
//! reader of a field value asks (ADR 0093).

use std::collections::HashMap;

use specforge_graph::{FieldForm, FieldForms, Reading};
use specforge_protocol_types::FieldType;

/// `doc` and `open` are kinds a loaded extension declares, `open` taking any field; `unregistered` is not.
fn forms() -> FieldForms {
    let declared: HashMap<(String, String), FieldForm> = [
        ("owner", FieldType::Reference),
        ("see_also", FieldType::ReferenceList),
        ("aliases", FieldType::StringList),
    ]
    .into_iter()
    .map(|(field, ty)| {
        (
            ("doc".to_string(), field.to_string()),
            FieldForm::new(ty, vec![]),
        )
    })
    .collect();
    FieldForms::new(
        declared,
        ["open".to_string()].into_iter().collect(),
        ["doc".to_string(), "open".to_string()]
            .into_iter()
            .collect(),
    )
}

#[test]
fn a_declared_field_reads_its_form() {
    let forms = forms();
    let Reading::Declared(form) = forms.reading("doc", "aliases") else {
        panic!("aliases is declared");
    };
    assert_eq!(form.field_type(), FieldType::StringList);
}

#[test]
fn an_open_kinds_undeclared_field_is_a_member() {
    assert_eq!(forms().reading("open", "levels"), Reading::Member);
}

/// A list entry `key [a, gh.issue:1]` with a bare word and a scheme ref, as the graph build stores it.
fn listing(key: &str) -> specforge_parser::FieldEntry {
    use specforge_common::{SourceSpan, Sym};
    use specforge_parser::{FieldEntry, FieldValue, ListItem, Written};
    let span = SourceSpan {
        file: Sym::new("t.spec"),
        start_line: 1,
        start_col: 1,
        end_line: 1,
        end_col: 2,
    };
    let item = |text: &str, written| ListItem {
        text: text.into(),
        span: span.clone(),
        written,
    };
    FieldEntry {
        key: Sym::new(key),
        value: FieldValue::List(vec![
            item("a", Written::Bare),
            item("gh.issue:1", Written::SchemeRef),
        ]),
        value_span: Some(span.clone()),
        annotations: Vec::new(),
        value_lexemes: Vec::new(),
    }
}

#[test]
fn a_loaded_kinds_undeclared_field_is_unrecognized() {
    use specforge_parser::Written;
    let forms = forms();
    let reading = forms.reading("doc", "unknown");
    assert_eq!(reading, Reading::Unrecognized);
    assert!(reading.references(&listing("unknown")).is_empty());
    assert!(!reading.may_name(Written::Bare) && !reading.may_name(Written::SchemeRef));
    assert!(!reading.is_single_reference());
}

#[test]
fn an_unregistered_kinds_field_is_undeclared() {
    let forms = forms();
    let reading = forms.reading("unregistered", "f");
    assert_eq!(reading, Reading::Undeclared);
    let entry = listing("f");
    let ids: Vec<&str> = reading
        .references(&entry)
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, ["a", "gh.issue:1"], "read structurally");
}

#[test]
fn only_a_declared_reference_is_a_single_reference() {
    let forms = forms();
    assert!(forms.reading("doc", "owner").is_single_reference());
    assert!(!forms.reading("doc", "see_also").is_single_reference());
    assert!(!forms.reading("doc", "aliases").is_single_reference());
    assert!(!forms.reading("open", "owner").is_single_reference());
    assert!(!forms.reading("doc", "unknown").is_single_reference());
}

#[test]
fn references_of_a_reference_list_are_its_items_with_their_spans() {
    use specforge_common::{SourceSpan, Sym};
    use specforge_parser::{FieldEntry, FieldValue, ListItem, Written};

    let span = |col| SourceSpan {
        file: Sym::new("t.spec"),
        start_line: 1,
        start_col: col,
        end_line: 1,
        end_col: col + 1,
    };
    let entry = FieldEntry {
        key: Sym::new("see_also"),
        value: FieldValue::List(vec![
            ListItem {
                text: "a".into(),
                span: span(3),
                written: Written::Bare,
            },
            ListItem {
                text: "b".into(),
                span: span(6),
                written: Written::Quoted,
            },
        ]),
        annotations: vec![],
        value_span: None,
        value_lexemes: Vec::new(),
    };
    let forms = forms();
    let references = forms.reading("doc", "see_also").references(&entry);
    let read: Vec<(&str, usize)> = references
        .iter()
        .map(|r| (r.id, r.span.as_ref().unwrap().start_col))
        .collect();
    assert_eq!(read, [("a", 3), ("b", 6)]);
}

#[test]
fn single_references_are_not_in_cycles() {
    use specforge_graph::{GraphConfig, GraphInputs, build_graph_with_config};

    let single = |kind: &str| {
        (
            (kind.to_string(), "other".to_string()),
            FieldForm::new(FieldType::Reference, vec![]),
        )
    };
    let config = GraphConfig {
        inputs: GraphInputs {
            field_forms: FieldForms::new(
                [single("alpha"), single("beta")].into_iter().collect(),
                Default::default(),
                Default::default(),
            ),
            ..Default::default()
        },
        ..Default::default()
    };
    let source = "alpha a1 \"A\" { other b1 }\nbeta b1 \"B\" { other a1 }\n";
    let (graph, diagnostics) =
        build_graph_with_config(&[specforge_parser::parse(source, "main.spec")], &config);
    assert!(
        diagnostics.iter().all(|d| d.code != "W061"),
        "{diagnostics:?}"
    );
    assert_eq!(graph.edge_count(), 2, "both edges are linked");
    assert_eq!(
        graph.cycles().len(),
        1,
        "a single reference is a dependency"
    );
}

/// `doc.owner` -> `team` (declared by a loaded extension), `doc.sponsor` -> `org` (declared by none),
/// `doc.note` with no target, and a member kind.
fn targeting_forms() -> FieldForms {
    let declared = [
        ("owner", Some("team")),
        ("sponsor", Some("org")),
        ("note", None),
    ]
    .into_iter()
    .map(|(field, target)| {
        let form = FieldForm::new(FieldType::Reference, vec![]);
        let form = match target {
            Some(kind) => form.targeting(kind),
            None => form,
        };
        (("doc".to_string(), field.to_string()), form)
    })
    .collect();
    FieldForms::new(
        declared,
        ["open".to_string()].into_iter().collect(),
        ["doc".to_string(), "team".to_string()]
            .into_iter()
            .collect(),
    )
}

#[test]
fn a_declared_target_kind_is_loaded_when_a_loaded_extension_declares_it() {
    let forms = targeting_forms();
    let owner = forms.target("doc", "owner").unwrap();
    assert_eq!((owner.loaded(), owner.absent()), (vec!["team"], vec![]));
}

#[test]
fn a_target_kind_no_loaded_extension_declares_is_absent() {
    let forms = targeting_forms();
    let sponsor = forms.target("doc", "sponsor").unwrap();
    assert_eq!((sponsor.loaded(), sponsor.absent()), (vec![], vec!["org"]));
    let listed: Vec<_> = forms
        .targets()
        .into_iter()
        .map(|((kind, field), t)| (kind.to_string(), field, t.kinds().collect::<Vec<_>>()))
        .collect();
    assert_eq!(
        listed,
        [
            ("doc".to_string(), "owner".to_string(), vec!["team"]),
            ("doc".to_string(), "sponsor".to_string(), vec!["org"]),
        ]
    );
}

#[test]
fn a_member_or_undeclared_field_has_no_target() {
    let forms = targeting_forms();
    assert_eq!(forms.target("doc", "note"), None, "no target kind declared");
    assert_eq!(forms.target("open", "anything"), None, "a member");
    assert_eq!(forms.target("doc", "missing"), None, "undeclared");
    assert_eq!(FieldForms::default().target("doc", "owner"), None);
}

#[test]
fn a_target_admits_only_its_own_kind() {
    let forms = targeting_forms();
    let team = forms.target("doc", "owner").unwrap();
    let org = forms.target("doc", "sponsor").unwrap();
    assert!(team.admits("team") && org.admits("org") && !team.admits("doc"));
    assert_eq!(org.only(), Some("org"));
}

#[test]
fn a_union_admits_each_listed_kind_and_a_member_path_reads_its_member() {
    let member = FieldForm::new(FieldType::Reference, vec![])
        .targeting_any(&["team".to_string(), "org".to_string()]);
    let block = FieldForm::new(FieldType::BlockList, vec![]).with_members(
        specforge_graph::field_form::BlockMembers::new(vec![("owner".to_string(), member)]),
    );
    let forms = FieldForms::new(
        [(("doc".to_string(), "uses".to_string()), block)].into(),
        Default::default(),
        ["doc".to_string(), "team".to_string()]
            .into_iter()
            .collect(),
    );
    let union = forms.target("doc", "uses.owner").unwrap();
    assert!(union.admits("team") && union.admits("org") && !union.admits("doc"));
    assert_eq!(
        (union.loaded(), union.absent()),
        (vec!["team"], vec!["org"])
    );
    assert_eq!(union.only(), None);
    assert_eq!(union.text(), "team or org");
    assert!(forms.target("doc", "uses").is_none());
    assert_eq!(forms.targets().len(), 1, "members are listed");
}
