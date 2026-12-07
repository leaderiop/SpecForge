//! The kinds an agent infers (ADR 0397 D8, D9): `specforge infer-guide` and the infer workflow's step 2 read one
//! predicate, so on a `@gsd/core` project they name the same kinds, and a workflow record's guide says no agent
//! infers it.

use serde_json::{Value, json};
use specforge_mcp::testing::Served;

use crate::support::pairing::{mcp_responses, served};
use crate::support::{Cli, TestProject};

/// A served project enabling only `@gsd/core`.
fn gsd_project() -> Served {
    served(TestProject::new().raw_config(
        json!({"name": "gsd", "version": "0.1.0", "spec_root": "spec", "extensions": ["@gsd/core"]})
            .to_string(),
    ))
}

/// The `kind` of each object in `list`.
fn kind_names(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap_or_else(|| panic!("{list}"))
        .iter()
        .map(|kind| kind["kind"].as_str().unwrap().to_string())
        .collect()
}

#[specforge_test_macros::test(requirement = "FEATURE-053")]
fn the_guide_and_the_workflow_name_the_same_kinds() {
    let mut tmp = gsd_project();
    let guide = Cli::on(tmp.project()).document(&["infer-guide"]);
    assert_eq!(guide.code, 0, "{}", guide.stderr);
    let kinds = kind_names(&guide.json["kinds"]);
    let not_inferred = kind_names(&guide.json["not_inferred"]);

    let calls = [json!({"method": "prompts/get", "params": {
        "name": "specforge://prompts/infer", "arguments": {"scope": "workflow"}}})];
    let response = mcp_responses(&mut tmp, &calls).remove(0);
    let instruction = response["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{response}"));
    let step2 = instruction
        .lines()
        .find(|line| line.starts_with("2. Identify entities"))
        .unwrap_or_else(|| panic!("{instruction}"));
    // The names between backticks: every odd piece of the line split at them.
    let named: Vec<&str> = step2.split('`').skip(1).step_by(2).collect();

    assert_eq!(named, kinds, "{step2}");
    assert_eq!(kinds.len(), 34, "{kinds:?}");
    assert!(kinds.iter().any(|kind| kind == "requirement"), "{kinds:?}");
    assert!(!kinds.iter().any(|kind| kind == "commit"), "{kinds:?}");
    assert_eq!(not_inferred.len(), 27, "{not_inferred:?}");
    assert!(
        not_inferred.iter().any(|kind| kind == "commit"),
        "{not_inferred:?}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-053")]
fn the_guide_of_a_record_kind_says_agents_do_not_infer_it() {
    let tmp = gsd_project();
    let cli = Cli::on(tmp.project());
    let commit = cli.run(&["infer-guide", "commit"]);
    assert_eq!(commit.code, 0, "{}", commit.stderr);
    assert_eq!(
        commit.stdout.lines().next(),
        Some(
            "Agents do not infer 'commit' entities from a codebase: records of the work, written by their extension's \
             commands."
        ),
        "{}",
        commit.stdout
    );
    let requirement = cli.document(&["infer-guide", "requirement"]);
    assert_eq!(requirement.json["kind"], "requirement");
    assert!(
        requirement.json.get("not_inferred").is_none(),
        "{}",
        requirement.json
    );
}
