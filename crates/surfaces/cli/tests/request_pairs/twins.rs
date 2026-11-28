//! The pairing table's rows for the command-line twins of MCP reads (ADR 0355): `search` and `specforge.search`,
//! `refs` and `specforge.find_references`, `trace --in` and `specforge.trace`'s `in`, `diff` and `specforge.diff`.
//! One table with the rows of `request_pairs` (ADR 0101 D5): [`super::pair`] and the unique-label test read both.

use serde_json::json;

use super::{Outcome, Pair, pair, rv1};

pub(super) const TWIN_PAIRS: &[Pair] = &[
    Pair {
        label: "search_entities",
        project: rv1,
        cli: &["search", "alpha", "--path", "{root}", "--format", "json"],
        exit: 0,
        tool: "specforge.search",
        arguments: || json!({"query": "alpha"}),
    },
    Pair {
        label: "search_field_without_value",
        project: rv1,
        cli: &[
            "search", "alpha", "--field", "text", "--path", "{root}", "--format", "json",
        ],
        exit: 2,
        tool: "specforge.search",
        arguments: || json!({"query": "alpha", "field": "text"}),
    },
    Pair {
        label: "refs_incoming",
        project: rv1,
        cli: &["refs", "gamma", "--path", "{root}", "--format", "json"],
        exit: 0,
        tool: "specforge.find_references",
        arguments: || json!({"entity_id": "gamma"}),
    },
    Pair {
        label: "refs_both_with_declaration",
        project: rv1,
        cli: &[
            "refs",
            "gamma",
            "--direction",
            "both",
            "--include-declaration",
            "--path",
            "{root}",
            "--format",
            "json",
        ],
        exit: 0,
        tool: "specforge.find_references",
        arguments: || json!({"entity_id": "gamma", "direction": "both", "include_declaration": true}),
    },
    Pair {
        label: "trace_in_entity",
        project: rv1,
        cli: &[
            "trace", "--in", "alpha", "--path", "{root}", "--format", "json",
        ],
        exit: 0,
        tool: "specforge.trace",
        arguments: || json!({"in": "alpha"}),
    },
    Pair {
        label: "trace_entity_and_in",
        project: rv1,
        cli: &[
            "trace", "alpha", "--in", "gamma", "--path", "{root}", "--format", "json",
        ],
        exit: 2,
        tool: "specforge.trace",
        arguments: || json!({"entity_id": "alpha", "in": "gamma"}),
    },
    Pair {
        label: "diff_outside_a_repository",
        project: rv1,
        cli: &["diff", "--path", "{root}", "--format", "json"],
        exit: 1,
        tool: "specforge.diff",
        arguments: || json!({}),
    },
    Pair {
        label: "diff_symmetric_range",
        project: rv1,
        cli: &["diff", "a...b", "--path", "{root}", "--format", "json"],
        exit: 2,
        tool: "specforge.diff",
        arguments: || json!({"range": "a...b"}),
    },
];

#[test]
fn search_is_one_request() {
    let (cli, _) = pair("search_entities");
    assert!(matches!(cli, Outcome::Answered(_)), "{cli:?}");
}

#[test]
fn search_field_without_value_is_refused_on_both() {
    assert_eq!(pair("search_field_without_value").0, Outcome::Refused);
}

#[test]
fn refs_is_one_request() {
    let (cli, _) = pair("refs_incoming");
    assert!(matches!(cli, Outcome::Answered(_)), "{cli:?}");
}

#[test]
fn refs_with_direction_and_declaration_is_one_request() {
    match pair("refs_both_with_declaration").0 {
        Outcome::Answered(document) => {
            let roles: Vec<&str> = document["locations"]
                .as_array()
                .unwrap()
                .iter()
                .map(|location| location["role"].as_str().unwrap())
                .collect();
            assert!(roles.contains(&"declaration"), "{document}");
        }
        Outcome::Refused => panic!("both surfaces refused"),
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-129")]
fn trace_in_is_one_request() {
    match pair("trace_in_entity").0 {
        Outcome::Answered(document) => {
            let first = &document["traces"][0]["entity_id"];
            assert_eq!(first, "alpha", "{document}");
        }
        Outcome::Refused => panic!("both surfaces refused"),
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-129")]
fn trace_entity_and_in_is_one_request() {
    assert_eq!(pair("trace_entity_and_in").0, Outcome::Refused);
}

#[specforge_test_macros::test(requirement = "FEATURE-142")]
fn diff_outside_a_repository_is_refused_on_both() {
    assert_eq!(pair("diff_outside_a_repository").0, Outcome::Refused);
}

#[specforge_test_macros::test(requirement = "FEATURE-142")]
fn diff_symmetric_range_is_refused_on_both() {
    assert_eq!(pair("diff_symmetric_range").0, Outcome::Refused);
}
