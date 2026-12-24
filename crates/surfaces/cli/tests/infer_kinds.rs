//! The kinds an agent infers (ADR 0397 D8, D9): `specforge infer-guide`, the infer prompt's overview, file and plan
//! scopes and the workflow's step 2 read one predicate, so on a `@gsd/core` project they name the same kinds; a
//! workflow record's guide and a collector's kind's guide say no agent infers it.

use serde_json::{Value, json};
use specforge_mcp::testing::Served;
use specforge_mcp::testing::rpc::prompt_payload;

use crate::support::pairing::{mcp_responses, served};
use crate::support::{Cli, TestProject};

/// A served project enabling only `extensions`, with one source file.
fn project_enabling(extensions: &[&str]) -> Served {
    served(
        TestProject::new()
            .raw_config(
                json!({"name": "p", "version": "0.1.0", "spec_root": "spec", "extensions": extensions})
                    .to_string(),
            )
            .file("src/main.rs", "fn main() {}\n"),
    )
}

/// A served project enabling only `@gsd/core`.
fn gsd_project() -> Served {
    project_enabling(&["@gsd/core"])
}

/// The infer prompt's answer for `scope`.
fn infer(tmp: &mut Served, scope: &str) -> Value {
    let calls = [json!({"method": "prompts/get", "params": {
        "name": "specforge://prompts/infer", "arguments": {"scope": scope}}})];
    mcp_responses(tmp, &calls).remove(0)
}

/// Why the guide says no agent infers a collector's kind.
const FACTS: &str = "facts a collector writes with `specforge collect`, never a spec file";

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

    let response = infer(&mut tmp, "workflow");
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

    // The prompt's overview and a file's scope list the same kinds in the same order; the plan the same set, in its
    // own priority order.
    let overview = prompt_payload(&infer(&mut tmp, "overview"));
    assert_eq!(kind_names(&overview["kinds"]), kinds, "{overview}");
    assert_eq!(
        kind_names(&overview["not_inferred"]),
        not_inferred,
        "{overview}"
    );
    let file = prompt_payload(&infer(&mut tmp, "file:src/main.rs"));
    assert_eq!(kind_names(&file["kinds"]), kinds, "{file}");
    let plan = prompt_payload(&infer(&mut tmp, "plan"));
    let mut planned = kind_names(&plan["kind_priorities"]);
    let mut listed = kinds.clone();
    planned.sort();
    listed.sort();
    assert_eq!(planned, listed, "{plan}");
}

/// A collector's kind (`@code/core`'s `coverage`): the overview names it apart with why, and its guide says no agent
/// infers it, as the CLI and the prompt's kind scope both write it.
#[specforge_test_macros::test(requirement = "FEATURE-053")]
fn the_guide_of_a_collected_kind_says_agents_do_not_infer_it() {
    let facts = FACTS;
    let mut tmp = project_enabling(&["@code/core"]);
    let cli = Cli::on(tmp.project());
    let overview = cli.document(&["infer-guide"]);
    assert_eq!(overview.code, 0, "{}", overview.stderr);
    assert!(
        !kind_names(&overview.json["kinds"]).contains(&"coverage".to_string()),
        "{}",
        overview.json
    );
    let coverage = overview.json["not_inferred"]
        .as_array()
        .unwrap_or_else(|| panic!("{}", overview.json))
        .iter()
        .find(|kind| kind["kind"] == "coverage")
        .unwrap_or_else(|| panic!("{}", overview.json));
    assert_eq!(coverage["why"], facts);

    let said = format!("Agents do not infer 'coverage' entities from a codebase: {facts}.");
    let view = cli.run(&["infer-guide", "coverage"]);
    assert_eq!(view.code, 0, "{}", view.stderr);
    assert_eq!(
        view.stdout.lines().next(),
        Some(said.as_str()),
        "{}",
        view.stdout
    );
    let response = infer(&mut tmp, "kind:coverage");
    let instruction = response["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{response}"));
    assert!(instruction.starts_with(&said), "{instruction}");
}

/// Each builtin kind a spec file writes (every kind the guide lists, but a collector's: E115) has an example that
/// checks with no error but the placeholders'.
#[specforge_test_macros::test(requirement = "FEATURE-053")]
fn builtin_examples_are_well_typed() {
    let tmp = project_enabling(&["@specforge/checks", "@gsd/core", "@code/core"]);
    let cli = Cli::on(tmp.project());

    let overview = cli.document(&["infer-guide"]).json;
    let kinds: Vec<&str> = ["kinds", "not_inferred"]
        .iter()
        .flat_map(|key| overview[*key].as_array().unwrap())
        .filter(|kind| kind["why"] != FACTS)
        .map(|kind| kind["kind"].as_str().unwrap())
        .collect();
    assert!(
        kinds.len() >= 61 && kinds.contains(&"requirement"),
        "{kinds:?}"
    );
    let examples: Vec<String> = kinds
        .iter()
        .map(|kind| {
            let guide = cli.document(&["infer-guide", kind]).json;
            guide["example"].as_str().unwrap().to_string()
        })
        .collect();
    tmp.project()
        .write("spec/examples.spec", examples.join("\n\n"));

    let report = cli.document(&["check"]).json;
    let codes: Vec<&str> = report
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    // The placeholders name no entity or file (E003, E016) and leave nested members out
    // (E006); the examples also write computed (E082) and harness (E083) fields. Nothing else is
    // wrong: no syntax error (E001), no value of the wrong type (E061).
    assert!(codes.contains(&"E003"), "{report}");
    for code in &codes {
        assert!(
            matches!(*code, "E003" | "E006" | "E016" | "E082" | "E083") || !code.starts_with('E'),
            "an example is wrong ({code}): {report}"
        );
    }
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

/// A guide is the project's own text and an example holds a declared value: into a pipe too, the guide holds no control
/// or bidirectional character, and keeps its lines (D-35(6)).
#[specforge_test_macros::test(requirement = "FEATURE-053")]
fn a_guide_s_text_acts_on_no_terminal_and_keeps_its_lines() {
    let hostile = "first\u{1b}[31m\nsecond\u{202e}\u{85}";
    let project = TestProject::new().enabling(&["@gsd/core"]).config(|c| {
        c["inference"] = json!({"global": hostile, "kinds": {"requirement": hostile}});
    });
    for args in [&["infer-guide"][..], &["infer-guide", "requirement"]] {
        let run = Cli::on(&project).run(args);
        assert_eq!(run.code, 0, "{}", run.stderr);
        assert!(
            !run.stdout.contains(['\u{1b}', '\u{202e}', '\u{85}']),
            "{args:?}: {:?}",
            run.stdout
        );
        let lines: Vec<&str> = run.stdout.lines().map(str::trim).collect();
        let at = lines
            .iter()
            .position(|line| line.ends_with(r"first\u{1b}[31m"));
        let at = at.unwrap_or_else(|| panic!("{args:?}: {}", run.stdout));
        assert_eq!(lines[at + 1], r"second\u{202e}\u{85}", "{args:?}");
    }
    // The document a program reads holds the text exact.
    let document = Cli::on(&project).document(&["infer-guide", "requirement"]);
    assert!(
        document
            .json
            .to_string()
            .contains(r"first\u001b[31m\nsecond"),
        "{}",
        document.json
    );
}
