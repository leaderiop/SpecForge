use specforge_extension_sdk::testing::MockHost;

use super::*;

const WITH_AUTHORED_TS: Kind = Kind::new(
    "stamped",
    "a kind with one authored and one computed timestamp",
    &[ts("stamped_at"), ts("updated").c()],
);

fn rules_of(kinds: &[&Kind]) -> Vec<serde_json::Value> {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@gsd/test", "0.0.0"));
    declare(&mut c, kinds);
    let text = MockHost::new(c)
        .describe_json("validation_rules")
        .expect("rules");
    let rules: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    rules["items"].as_array().cloned().unwrap_or_default()
}

#[test]
fn an_authored_ts_field_gets_e107_and_a_computed_one_does_not() {
    let rules = rules_of(&[&WITH_AUTHORED_TS]);
    assert_eq!(rules.len(), 1, "{rules:?}");
    assert_eq!(rules[0]["target_kind"], "stamped");
    assert_eq!(rules[0]["field"], "stamped_at");
    assert!(rules[0]["code"].to_string().contains("E107"), "{rules:?}");
}

const RESOLVED: &[Field] = &[str("by"), ts("at"), date("on")];
const WITH_TS_MEMBERS: Kind = Kind::new(
    "stamped_blocks",
    "an authored block, an authored list and a harness block, each with a timestamp member",
    &[
        block("resolved", RESOLVED),
        blocks("history", RESOLVED),
        block("completion", RESOLVED).h(),
    ],
);

#[test]
fn an_authored_ts_member_gets_e107_and_a_harness_blocks_member_does_not() {
    let rules = rules_of(&[&WITH_TS_MEMBERS]);
    let mut fields: Vec<&str> = rules
        .iter()
        .map(|r| r["field"].as_str().expect("a field"))
        .collect();
    fields.sort_unstable();
    assert_eq!(fields, ["history.at", "resolved.at"], "{rules:?}");
    assert!(
        rules.iter().all(|r| r["code"].to_string().contains("E107")),
        "{rules:?}"
    );
}

#[test]
fn a_local_time_is_e107() {
    let pattern = regex::Regex::new(RFC3339_UTC).expect("a pattern");
    for refused in [
        "2026-10-28T09:30:00+02:00",
        "2026-10-28 09:30:00Z",
        "2026-10-28",
        "2026-10-28T09:30Z",
        "2026-10-28T09:30:00",
        "2026-10-28T09:30:00z",
        "\u{662}\u{660}\u{662}\u{666}-10-28T09:30:00Z",
        "2026-13-45T25:61:61Z",
        "2026-00-10T09:30:00Z",
    ] {
        assert!(!pattern.is_match(refused), "{refused} is refused");
    }
    for accepted in ["2026-10-28T09:30:00Z", "2026-10-28T09:30:00.123Z"] {
        assert!(pattern.is_match(accepted), "{accepted} is accepted");
    }
}

const PEER: &[Field] = &[rf("peer", "stamped").r(), str("reason")];
const SETTLED: &[Field] = &[en("rating", &["a"]), rf("settled_by", "stamped")];
const WITH_REFERENCE_MEMBERS: Kind = Kind::new(
    "linked",
    "a kind with a reference member of a block list and of a block",
    &[blocks("coupling", PEER), block("reversibility", SETTLED)],
);

#[test]
fn a_reference_member_declares_its_edge() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@gsd/test", "0.0.0"));
    declare(&mut c, &[&WITH_REFERENCE_MEMBERS]);
    let text = MockHost::new(c).describe_json("edges").expect("edges");
    let edges: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let mut labels: Vec<String> = edges["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|e| e["label"].as_str().unwrap_or_default().to_string())
        .collect();
    labels.sort();
    assert_eq!(
        labels,
        ["LinkedCouplingPeer", "LinkedReversibilitySettledBy"],
        "{edges}"
    );
}

const CHECKED: &[Field] = &[str("ref").r(), en("status", &["pass", "fail"]).c()];
const WITH_COMPUTED_MEMBER: Kind = Kind::new(
    "checked",
    "a computed field, an authored block with a computed member and a computed block",
    &[
        str("duration").c(),
        blocks("checks", CHECKED),
        block("actuals", &[int("tasks")]).c(),
    ],
);

#[test]
fn a_computed_member_is_listed_as_kind_field_member() {
    assert_eq!(
        computed(&[&WITH_COMPUTED_MEMBER]),
        [
            "checked.duration",
            "checked.checks.status",
            "checked.actuals"
        ]
    );
}

const REQUIRED_HUMAN_ON_AN_AGENT_KIND: Kind = Kind::new(
    "forged",
    "an agent kind with a required human field",
    &[str("by").u().r()],
);

#[test]
#[should_panic(expected = "a required human field needs a human kind")]
fn a_required_human_field_of_an_agent_kind_is_refused_at_declare_time() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@gsd/test", "0.0.0"));
    declare(&mut c, &[&REQUIRED_HUMAN_ON_AN_AGENT_KIND]);
}

const ORDERED: Kind = Kind::new(
    "ordered",
    "a kind complete once shipped",
    &[en("status", &["open", "shipped"]).c()],
)
.complete_when("status", &["shipped"]);

#[test]
fn a_kind_declares_when_its_entities_are_complete() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@gsd/test", "0.0.0"));
    declare(&mut c, &[&ORDERED, &WITH_AUTHORED_TS]);
    let text = MockHost::new(c).describe_json("entities").expect("kinds");
    let kinds: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let of = |name: &str| {
        kinds["items"]
            .as_array()
            .and_then(|kinds| kinds.iter().find(|k| k["name"] == name))
            .map(|k| k["complete_when"].clone())
            .expect("the kind")
    };
    assert_eq!(
        of("ordered"),
        serde_json::json!({"field": "status", "values": ["shipped"]})
    );
    assert!(of("stamped").is_null());
}

const LOCATOR: &[Field] = &[str("note"), path("file", Mode::Planned)];
const PATHED: Kind = Kind::new(
    "pathed",
    "a kind with a path field of each mode, a computed one and a block member",
    &[
        paths("planned", Mode::Planned),
        path("open", Mode::WhileOpen),
        paths("present", Mode::Present),
        paths("history", Mode::History),
        paths("covered", Mode::Present).c(),
        blocks("located", LOCATOR),
    ],
);

/// The field `path` (`field` or `block.member`) of kind `pathed`, as the declaration writes it.
fn declared(path: &str) -> serde_json::Value {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@gsd/test", "0.0.0"));
    declare(&mut c, &[&PATHED]);
    let declaration = serde_json::to_value(c.declaration()).expect("JSON");
    let named = |list: &serde_json::Value, name: &str| {
        list.as_array()
            .and_then(|items| items.iter().find(|f| f["name"] == name))
            .cloned()
            .unwrap_or_else(|| panic!("'{name}' is declared"))
    };
    let mut parts = path.split('.');
    let mut found = named(
        &declaration["entities"][0]["fields"],
        parts.next().expect("a field"),
    );
    if let Some(member) = parts.next() {
        found = named(&found["members"], member);
    }
    found
}

/// The checker of each check `field` names.
fn checkers(field: &serde_json::Value) -> Vec<String> {
    field["checks"]
        .as_array()
        .map(|checks| {
            checks
                .iter()
                .map(|c| c["checker"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_planned_path_declares_a_file_check_that_waits() {
    for path in ["planned", "located.file"] {
        let field = declared(path);
        assert_eq!(checkers(&field), ["@specforge/checks:file"], "{path}");
        assert_eq!(field["checks_while"], "complete", "{path}");
    }
    assert_eq!(declared("planned")["field_type"], "string_list");
    assert_eq!(declared("located.file")["field_type"], "string");
}

#[test]
fn a_while_open_path_is_checked_while_pending() {
    let field = declared("open");
    assert_eq!(checkers(&field), ["@specforge/checks:file"]);
    assert_eq!(field["checks_while"], "pending");
    let present = declared("present");
    assert_eq!(checkers(&present), ["@specforge/checks:file"]);
    assert!(present["checks_while"].is_null());
}

#[test]
fn a_history_path_has_no_check() {
    let field = declared("history");
    assert!(checkers(&field).is_empty(), "{field}");
    assert!(field["checks_while"].is_null());
}

#[test]
fn a_computed_path_has_no_check() {
    let field = declared("covered");
    assert!(checkers(&field).is_empty(), "{field}");
    assert!(field["checks_while"].is_null());
}

#[test]
fn path_fields_lists_each_path_with_its_mode_and_writer() {
    let found: Vec<(String, Mode, bool)> = path_fields(&[&PATHED])
        .into_iter()
        .map(|p| (p.name(), p.mode, p.writer == Writer::Author))
        .collect();
    let row = |name: &str, mode, authored| (name.to_string(), mode, authored);
    assert_eq!(
        found,
        [
            row("pathed.planned", Mode::Planned, true),
            row("pathed.open", Mode::WhileOpen, true),
            row("pathed.present", Mode::Present, true),
            row("pathed.history", Mode::History, true),
            row("pathed.covered", Mode::Present, false),
            row("pathed.located.file", Mode::Planned, true),
        ]
    );
}

const MEASURED: Kind = Kind::new(
    "measured",
    "a kind with whole-bounded, decimal-bounded and unbounded numbers",
    &[
        num("threshold").range(0, 100),
        num("ratio").within("0.05", "0.95"),
        block("metric", &[str("name"), num("threshold")]),
    ],
);

/// The field `path` (`field` or `block.member`) of `kind`, as the declaration writes it.
fn declared_in(kind: &Kind, path: &str) -> serde_json::Value {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@gsd/test", "0.0.0"));
    declare(&mut c, &[kind]);
    let declaration = serde_json::to_value(c.declaration()).expect("JSON");
    let named = |list: &serde_json::Value, name: &str| {
        list.as_array()
            .and_then(|items| items.iter().find(|f| f["name"] == name))
            .cloned()
            .unwrap_or_else(|| panic!("'{name}' is declared"))
    };
    let mut parts = path.split('.');
    let mut found = named(
        &declaration["entities"][0]["fields"],
        parts.next().expect("a field"),
    );
    if let Some(member) = parts.next() {
        found = named(&found["members"], member);
    }
    found
}

#[test]
fn a_num_field_declares_a_number_with_its_bounds() {
    let threshold = declared_in(&MEASURED, "threshold");
    assert_eq!(threshold["field_type"], "number");
    assert_eq!(threshold["minimum"], serde_json::json!(0));
    assert_eq!(threshold["maximum"], serde_json::json!(100));
}

#[test]
fn a_num_field_takes_decimal_bounds() {
    let ratio = declared_in(&MEASURED, "ratio");
    assert_eq!(ratio["field_type"], "number");
    assert_eq!(ratio["minimum"], serde_json::json!(0.05));
    assert_eq!(ratio["maximum"], serde_json::json!(0.95));
}

#[test]
fn a_num_member_of_a_block_declares_a_number_member() {
    let member = declared_in(&MEASURED, "metric.threshold");
    assert_eq!(member["field_type"], "number");
    assert!(
        member.get("minimum").is_none_or(serde_json::Value::is_null),
        "{member}"
    );
}

#[test]
#[should_panic(expected = "measured.ratio: the bound '1,5' is refused: '1,5' is no decimal number")]
fn a_decimal_bound_that_is_no_decimal_is_refused_at_declare_time() {
    const BAD: Kind = Kind::new(
        "measured",
        "a bound that is no decimal",
        &[num("ratio").within("0", "1,5")],
    );
    declared_in(&BAD, "ratio");
}

#[test]
#[should_panic(expected = "measured.count: within bounds a num only")]
fn within_on_a_field_that_is_no_num_is_refused_at_declare_time() {
    const BAD: Kind = Kind::new(
        "measured",
        "within on an int",
        &[int("count").within("0", "1")],
    );
    declared_in(&BAD, "count");
}

const GLOSSED: Kind = Kind::new(
    "glossed",
    "a kind with a computed reference list to two kinds",
    &[rfs_any("used_in", &["a", "b"]).c()],
);

/// A computed union is declared like an authored one: the kinds it may name, no single target kind, and one edge
/// that names no target kind; the derive pass lists it among the fields it computes.
#[test]
fn a_computed_union_declares_its_kinds_and_one_edge() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@gsd/test", "0.0.0"));
    declare(&mut c, &[&GLOSSED]);
    let host = MockHost::new(c);
    let read = |category: &str| -> serde_json::Value {
        serde_json::from_str(&host.describe_json(category).expect(category)).expect("JSON")
    };
    let entities = read("entities");
    let field = &entities["items"][0]["fields"][0];
    assert_eq!(field["name"], "used_in", "{field}");
    assert_eq!(field["writer"], "computed", "{field}");
    assert_eq!(field["field_type"], "reference_list", "{field}");
    assert_eq!(
        field["target_kinds"],
        serde_json::json!(["a", "b"]),
        "{field}"
    );
    assert!(field["target_kind"].is_null(), "{field}");
    assert_eq!(field["edge"], "GlossedUsedIn", "{field}");
    let edges = read("edges");
    let items = edges["items"].as_array().expect("edges");
    assert_eq!(items.len(), 1, "{edges}");
    assert_eq!(items[0]["label"], "GlossedUsedIn");
    assert_eq!(items[0]["source_kind"], "glossed");
    assert!(items[0]["target_kind"].is_null(), "{edges}");
    assert_eq!(computed(&[&GLOSSED]), ["glossed.used_in"]);
}

const RECORDED: Kind = Kind::new("recorded", "a record of the work", &[str("by")]).never_inferred();
const STATED: Kind = Kind::new("stated", "a statement about the project", &[str("by")]);

/// A kind declared `never_inferred` reads it in the MockHost declaration; another kind has no such key (ADR 0397 D8).
#[test]
fn a_never_inferred_kind_declares_it_and_another_kind_does_not() {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@gsd/test", "0.0.0"));
    declare(&mut c, &[&RECORDED, &STATED]);
    let entities: serde_json::Value = serde_json::from_str(
        &MockHost::new(c)
            .describe_json("entities")
            .expect("entities"),
    )
    .expect("JSON");
    assert_eq!(entities["items"][0]["name"], "recorded", "{entities}");
    assert_eq!(entities["items"][0]["never_inferred"], true, "{entities}");
    assert_eq!(entities["items"][1]["name"], "stated", "{entities}");
    assert!(
        entities["items"][1].get("never_inferred").is_none(),
        "{entities}"
    );
}
