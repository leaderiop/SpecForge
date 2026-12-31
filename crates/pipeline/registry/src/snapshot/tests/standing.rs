use specforge_test_macros::test as specforge_test;

use super::{declared, snapshot, w004, w004_ids};
use crate::entity::{EntityRecord, Exemption};
use crate::snapshot::Standing;
use crate::snapshot::wire::pass_entity;
use specforge_common::coverage::Status;
use specforge_protocol_types::ValidationRuleDescriptor;

#[specforge_test(requirement = "INVARIANT-140")]
fn a_union_type_owes_no_obligations() {
    let ids = w004_ids(
        "type Status = active | inactive\n\ntype Plain \"Plain\" {\n  id string\n}\n",
        false,
    );
    assert_eq!(ids, ["Plain"]);
}

#[test]
fn an_enum_values_list_is_not_a_union() {
    let ids = w004_ids(
        "type Priority \"Priority\" {\n  values [high, low]\n}\n\n\
         type Feature \"Feature\" {\n  variants string[]\n}\n",
        false,
    );
    assert_eq!(ids, ["Feature", "Priority"]);
}

#[specforge_test(requirement = "INVARIANT-140")]
fn an_abstract_entity_owes_no_obligations_when_its_kind_declares_the_flag() {
    let source = "behavior base \"Base\" {\n  contract \"The system MUST work\"\n  abstract true\n}\n\n\
                      behavior concrete \"Concrete\" {\n  contract \"The system MUST work\"\n  abstract false\n}\n";
    assert_eq!(w004_ids(source, true), ["concrete"]);
    // Without a registry entry declaring it, `abstract` is just a name.
    assert_eq!(w004_ids(source, false), ["base", "concrete"]);
}

/// Production coerces a quoted `"false"` on a `bool` flag to `false` (the graph
/// build's field forms), so it exempts nothing. Needs the graph built with the
/// registry build's own inputs, as `graph_of` does.
#[test]
fn a_quoted_false_flag_exempts_nothing() {
    let source = "behavior q \"Q\" {\n  abstract \"false\"\n}\n\nbehavior t \"T\" {\n  abstract \"true\"\n}\n";
    let registries = declared(&[("behavior", true, true)], true, vec![w004("behavior")]);
    let snapshot = snapshot(source, &registries);
    assert_eq!(snapshot.standing("q").unwrap().exemption, None);
    assert_eq!(w004_ids(source, true), ["q"]);
    assert_eq!(
        snapshot.standing("t").unwrap().exemption,
        Some(Exemption::Flag {
            field: "abstract".into()
        })
    );
}

/// The ids of `source`'s entities whose kind is testable, under `kinds`
/// as `(name, testable, supports_verify)`.
fn testable_ids(source: &str, kinds: &[(&str, bool, bool)]) -> Vec<String> {
    let snapshot = snapshot(source, &declared(kinds, false, Vec::new()));
    snapshot
        .iter()
        .filter(|(_, standing)| standing.testable)
        .map(|(record, _)| record.id.clone())
        .collect()
}

#[specforge_test(requirement = "INVARIANT-140")]
fn no_kind_is_testable_unless_an_extension_says_so() {
    let source = "behavior login \"Login\" {\n}\n";
    assert!(testable_ids(source, &[]).is_empty());
    assert!(testable_ids(source, &[("behavior", false, false)]).is_empty());
}

#[specforge_test(requirement = "INVARIANT-140")]
fn only_kinds_declared_testable_count() {
    let kinds = [
        ("behavior", true, true),
        ("type", true, true),
        // Accepts verify statements but does not count toward coverage.
        ("property", false, true),
        ("feature", false, false),
    ];
    let source = "behavior b \"B\" {\n}\n\ntype t \"T\" {\n}\n\n\
                      property p \"P\" {\n  verify unit \"holds\"\n}\n\nfeature f \"F\" {\n}\n";
    assert_eq!(testable_ids(source, &kinds), ["b", "t"]);
}

#[specforge_test(requirement = "FEATURE-016")]
fn an_entity_owes_obligations_when_a_rule_applies_and_nothing_exempts_it() {
    let kinds = [
        ("behavior", true, true),
        ("type", true, true),
        ("memo", false, false),
    ];
    let source = "behavior open \"Open\" {\n}\n\nbehavior base \"Base\" {\n  abstract true\n}\n\n\
                      type Status = active | inactive\n\ntype Plain \"Plain\" {\n  id string\n}\n\n\
                      memo note \"Note\" {\n}\n";
    let owes = |rules: Vec<ValidationRuleDescriptor>| -> Vec<String> {
        let registries = declared(&kinds, true, rules);
        snapshot(source, &registries)
            .iter()
            .filter(|(_, standing)| standing.owes_obligations())
            .map(|(record, _)| record.id.clone())
            .collect()
    };
    // What an entity declares is its own, rule or not.
    for (record, standing) in snapshot(source, &declared(&kinds, true, Vec::new())).iter() {
        assert_eq!(
            standing.declares_obligations(),
            !record.obligations.is_empty(),
            "{}",
            record.id
        );
    }
    // No rule: nobody owes anything.
    assert!(owes(Vec::new()).is_empty());
    // A rule on `behavior`: its entities owe, unless a flag exempts.
    assert_eq!(owes(vec![w004("behavior")]), ["open"]);
    // A rule without a target kind applies to every kind; a union body,
    // a flag and a kind without `verify` still exempt.
    let mut untargeted = w004("behavior");
    untargeted.target_kind = None;
    assert_eq!(owes(vec![untargeted]), ["Plain", "open"]);
    // What exempts each, decided once.
    let registries = declared(&kinds, true, Vec::new());
    let exemptions: Vec<(String, Option<Exemption>)> = snapshot(source, &registries)
        .iter()
        .map(|(record, standing)| {
            assert_eq!(record.exemption, standing.exemption);
            (record.id.clone(), standing.exemption.clone())
        })
        .collect();
    assert_eq!(
        exemptions,
        [
            ("Plain".to_string(), None),
            ("Status".to_string(), Some(Exemption::Union)),
            (
                "base".to_string(),
                Some(Exemption::Flag {
                    field: "abstract".to_string()
                })
            ),
            ("note".to_string(), Some(Exemption::NoVerify)),
            ("open".to_string(), None),
        ]
    );
}

#[specforge_test(requirement = "FEATURE-016")]
fn standing_counts_and_answers_its_status() {
    let span = specforge_common::SourceSpan {
        file: specforge_common::Sym::new("t.spec"),
        start_line: 1,
        start_col: 1,
        end_line: 1,
        end_col: 1,
    };
    let exemptions = [
        None,
        Some(Exemption::Union),
        Some(Exemption::Flag {
            field: "abstract".into(),
        }),
        Some(Exemption::NoVerify),
    ];
    let mut combinations = 0;
    for testable in [false, true] {
        for rule in [None, Some("W004".to_string())] {
            for exemption in &exemptions {
                for declared in [0, 1] {
                    let mut record = EntityRecord::new("item", "a", &span);
                    record.exemption = exemption.clone();
                    if declared == 1 {
                        record = record.with_obligation("unit", "works");
                    }
                    let standing = Standing {
                        testable,
                        rule: rule.clone(),
                        exemption: exemption.clone(),
                        declared,
                    };
                    let pass = pass_entity(&record, &standing, false);
                    assert_eq!(pass.owes_none, !standing.owes_obligations(), "{standing:?}");
                    let counts =
                        testable && ((rule.is_some() && exemption.is_none()) || declared > 0);
                    assert_eq!(standing.counts(), counts, "{standing:?}");
                    let status = match (testable, counts) {
                        (false, _) => Status::NotTestable,
                        (true, false) => Status::Exempt,
                        (true, true) => Status::Uncovered,
                    };
                    assert_eq!(standing.status(), status, "{standing:?}");
                    assert_eq!(standing.status().counts(), counts, "{standing:?}");
                    combinations += 1;
                }
            }
        }
    }
    assert_eq!(combinations, 32);
    // Named rows of the table, written out rather than derived from the rule the loop restates.
    let of = |testable, rule: Option<&str>, exemption, declared| {
        let rule = rule.map(str::to_string);
        Standing {
            testable,
            rule,
            exemption,
            declared,
        }
        .status()
    };
    assert_eq!(of(false, Some("W004"), None, 1), Status::NotTestable);
    assert_eq!(of(true, None, None, 0), Status::Exempt);
    assert_eq!(of(true, Some("W004"), None, 0), Status::Uncovered);
    assert_eq!(
        of(true, Some("W004"), Some(Exemption::NoVerify), 0),
        Status::Exempt
    );
    assert_eq!(of(true, None, Some(Exemption::Union), 1), Status::Uncovered);
}

#[specforge_test(requirement = "FEATURE-016")]
fn statuses_are_every_entitys_standing_status_by_id() {
    let registries = declared(
        &[
            ("behavior", true, true),
            ("type", true, true),
            ("memo", false, false),
        ],
        true,
        vec![w004("behavior"), w004("type")],
    );
    let source = "behavior open \"Open\" {\n  features [base]\n  verify unit \"works\"\n}\n\n\
                      behavior other \"Other\" {\n  features [base]\n}\n\n\
                      behavior base \"Base\" {\n  abstract true\n}\n\n\
                      type Status = active | inactive\n\ntype Plain \"Plain\" {\n  id string\n}\n\n\
                      memo note \"Note\" {\n}\n";
    let snapshot = snapshot(source, &registries);
    let statuses = snapshot.statuses();
    let ids: Vec<&str> = statuses.keys().map(String::as_str).collect();
    let expected: Vec<&str> = snapshot.records().iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, expected);
    for (id, status) in &statuses {
        assert_eq!(
            Some(*status),
            snapshot.standing(id).map(Standing::status),
            "{id}"
        );
    }
    assert_eq!(statuses["open"], Status::Uncovered);
    assert_eq!(statuses["other"], Status::Uncovered);
    assert_eq!(statuses["base"], Status::Exempt);
    assert_eq!(statuses["Status"], Status::Exempt);
    assert_eq!(statuses["note"], Status::NotTestable);
}
