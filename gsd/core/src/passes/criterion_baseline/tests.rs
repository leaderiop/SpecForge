//! The rules' fires and silent cases, and upstream's grammar: the values, the operators, the trailing parts, the
//! same-line close and the allow marker.

use serde_json::json;

use super::*;

/// A task of plan `v/1/1-01` writing `acceptance` (and `action`, never judged).
fn task(acceptance: &[&str], action: &str) -> PassEntity {
    let mut t = PassEntity {
        id: "v/1/1-01/T1".into(),
        kind: "task".into(),
        ..Default::default()
    };
    t.fields.insert("acceptance".into(), acceptance.join(", "));
    t.values.insert("acceptance".into(), json!(acceptance));
    t.fields.insert("action".into(), action.into());
    t
}

fn plan(texts: &[(&str, &str)]) -> PassEntity {
    let mut p = PassEntity {
        id: "v/1/1-01".into(),
        kind: "plan".into(),
        ..Default::default()
    };
    for (field, text) in texts {
        p.fields.insert((*field).into(), (*text).into());
    }
    p
}

fn codes_of(entities: Vec<PassEntity>) -> Vec<String> {
    check(&PassInput {
        entities,
        ..Default::default()
    })
    .into_iter()
    .map(|d| d.code)
    .collect()
}

fn codes(acceptance: &[&str]) -> Vec<String> {
    codes_of(vec![plan(&[]), task(acceptance, "x")])
}

#[test]
fn e325_fires_on_a_criterion_already_true_at_head() {
    let found = check(&PassInput {
        entities: vec![
            plan(&[]),
            task(&["`grep -c foo src/a.rs` [HEAD=3 EXPECT==3]"], "x"),
        ],
        ..Default::default()
    });
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, "E325");
    assert_eq!(found[0].severity, PassSeverity::Error);
    assert_eq!(found[0].entity.as_deref(), Some("v/1/1-01/T1"));
    assert!(
        found[0].message.contains("already holds at HEAD (3 == 3)"),
        "{}",
        found[0].message
    );
    for holds in [
        "[HEAD=absent EXPECT!=present]",
        "[HEAD=5 EXPECT>=4]",
        "[HEAD=error:2 EXPECT==error:2]",
        "[ HEAD = 0 EXPECT &lt; 1 ]",
        "[HEAD=-3 EXPECT<=-3 @abc1234]",
    ] {
        assert_eq!(codes(&[holds]), ["E325"], "{holds}");
    }
}

#[test]
fn e325_is_silent_on_a_criterion_that_fails_at_head() {
    for discriminating in [
        "[HEAD=3 EXPECT==4]",
        "[HEAD=absent EXPECT==present]",
        "[HEAD=present EXPECT>0]",
        "[HEAD=2 EXPECT&gt;2]",
        "[HEAD=error:1 EXPECT!=error:1]",
    ] {
        assert_eq!(
            codes(&[discriminating]),
            Vec::<String>::new(),
            "{discriminating}"
        );
    }
}

#[test]
fn a_guard_with_its_mutation_suppresses_e325() {
    assert!(codes(&["[HEAD=3 EXPECT==3 GUARD MUTATION: tests/guard.rs#L4]"]).is_empty());
    assert_eq!(
        codes(&["[HEAD=3 EXPECT==3 @abc1234 GUARD MUTATION: r1 UNPINNED]"]),
        ["W326"]
    );
    // a GUARD without its MUTATION reference still fires, and says so
    let found = check(&PassInput {
        entities: vec![plan(&[]), task(&["[HEAD=3 EXPECT==3 GUARD]"], "x")],
        ..Default::default()
    });
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .message
            .contains("GUARD is present but its MUTATION reference is missing")
    );
    assert_eq!(codes(&["[HEAD=3 EXPECT==3 GUARD MUTATION: ]"]), ["E325"]);
}

#[test]
fn a_legacy_baseline_comment_is_w326() {
    assert_eq!(codes(&["`grep -c x a.rs` # baseline at HEAD: 3"]), ["W326"]);
    assert_eq!(codes(&["#Baseline  AT\thead :"]), ["W326"]);
    assert!(codes(&["# baseline at the HEAD: 3", "#baselineat HEAD:"]).is_empty());
}

#[test]
fn an_unreadable_notation_is_w326() {
    for unreadable in [
        "[HEAD=3 EXPECT=3]",
        "[HEAD=3 EXPECT===3]",
        "[HEAD=three EXPECT==3]",
        "[HEAD=1234567890123456 EXPECT==3]",
        "[HEAD=error:256 EXPECT==3]",
        "[HEAD=absent EXPECT>present]",
        "[HEAD=3 EXPECT==4 trailing]",
        "[HEAD=3 EXPECT==4 @XYZ]",
        "[HEAD=3 EXPECT==4 @abc1234 UNPINNED]",
        "[HEAD=3 EXPECT==4",
    ] {
        assert_eq!(codes(&[unreadable]), ["W326"], "{unreadable}");
    }
    // the closing `]` is looked for on the same line, at most 500 characters on
    assert_eq!(codes(&["[HEAD=3 EXPECT==4\n]"]), ["W326"]);
    let far = format!("[HEAD=3 EXPECT==4 GUARD MUTATION: {}]", "r".repeat(500));
    assert_eq!(codes(&[&far]), ["W326"]);
}

#[test]
fn the_allow_marker_silences_its_rule() {
    let allow_b1 = "<!-- plan-criteria-allow: B1 - the count is the guard itself -->";
    let entities = vec![
        plan(&[("objective", allow_b1)]),
        task(&["[HEAD=3 EXPECT==3]", "# baseline at HEAD: 3"], "x"),
    ];
    assert_eq!(codes_of(entities), ["W326"]);
    let entities = vec![
        plan(&[]),
        task(
            &["[HEAD=3 EXPECT==3]"],
            "<!-- plan-criteria-allow: B1 - x -->",
        ),
    ];
    assert!(codes_of(entities).is_empty());
    // no reason, no allow
    assert!(allowed("<!-- plan-criteria-allow: B1 -  -->").is_empty());
    assert!(allowed("<!-- plan-criteria-allow: B3 - x -->").is_empty());
    assert_eq!(
        allowed("<!--plan-criteria-allow:R6 -  why  -->\n<!-- plan-criteria-allow: B2 - y -->"),
        ["B2".to_string(), "R6".to_string()].into_iter().collect()
    );
}

#[test]
fn text_outside_the_criteria_zones_is_never_judged() {
    assert!(
        codes_of(vec![
            plan(&[("objective", "[HEAD=3 EXPECT==3]")]),
            task(&[], "[HEAD=3 EXPECT==3] # baseline at HEAD: 3")
        ])
        .is_empty()
    );
    // `verify` items, `verify_text` and `verify_human` are zones
    let mut t = task(&[], "x");
    t.values.insert(
        "verify".into(),
        json!([{"automated": "test $(grep -c x a) -eq 3 # [HEAD=3 EXPECT==3]", "fails_when": "# baseline at HEAD: 1"}]),
    );
    t.fields
        .insert("verify_text".into(), "[HEAD=1 EXPECT>=1]".into());
    t.fields.insert("verify_human".into(), "[HEAD=x]".into());
    assert_eq!(
        codes_of(vec![plan(&[]), t]),
        ["E325", "W326", "E325", "W326"]
    );
}

#[test]
fn the_grammar_is_upstreams() {
    assert_eq!(value("-0"), Some(Value::Integer(0)));
    assert_eq!(
        value("999999999999999"),
        Some(Value::Integer(999_999_999_999_999))
    );
    assert_eq!(value("+1"), None);
    assert_eq!(value("error:0"), None);
    assert_eq!(value("error:255"), Some(Value::Error(255)));
    assert_eq!(value("error:1000"), None);
    assert_eq!(holds(Value::Absent, ">", Value::Integer(0)), Some(false));
    assert_eq!(holds(Value::Integer(1), ">", Value::Absent), None);
    let n = parse(" HEAD=1 EXPECT>0 @abc1234 GUARD MUTATION: tests/x.rs:12 ")
        .notation
        .expect("a notation");
    assert_eq!(n.rev.as_deref(), Some("abc1234"));
    assert_eq!(n.mutation.as_deref(), Some("tests/x.rs:12"));
    let misplaced = parse("HEAD=1 EXPECT>0 GUARD MUTATION: ref @abc1234");
    assert_eq!(
        misplaced.notation.and_then(|n| n.mutation).as_deref(),
        Some("ref")
    );
    assert_eq!(misplaced.problems.len(), 1);
}
