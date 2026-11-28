use crate::support::{Cli, TestProject};
use specforge_ops::testing::specs;
use specforge_test_macros::test as specforge_test;

const SPEC_CONTENT: &str = r#"
behavior alpha "Alpha" { contract "first" features [gamma] }
behavior beta "Beta" { contract "second" features [gamma] }
feature gamma "Gamma" { problem "third" }
"#;

#[test]
fn trace_produces_upstream_and_downstream_json() {
    let dir = TestProject::new()
        .without_config()
        .files(&[("main.spec", SPEC_CONTENT)]);

    let output = Cli::on(&dir).command(&["trace", "alpha"]).output().unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("invalid JSON: {}\noutput: {}", e, stdout));

    assert_eq!(parsed["entity_id"], "alpha");
    assert!(parsed["upstream"].is_array());
    assert!(parsed["downstream"].is_array());
    assert!(parsed["schema_version"].is_string());

    // alpha has downstream = gamma (alpha -> gamma via features)
    let downstream = parsed["downstream"].as_array().unwrap();
    assert!(downstream.iter().any(|l| l["entity_id"] == "gamma"));
}

#[test]
fn trace_nonexistent_entity_exits_one() {
    let dir = TestProject::new()
        .without_config()
        .files(&[("main.spec", SPEC_CONTENT)]);

    Cli::on(&dir)
        .command(&["trace", "nonexistent"])
        .assert()
        .code(1);
}

/// `specforge trace --plan <plan>` over the project: the exit code, stdout, stderr.
fn trace_plan(dir: &TestProject, plan: &str, extra: &[&str]) -> (Option<i32>, String, String) {
    dir.write("plan.json", plan);
    let plan_path = dir.root().join("plan.json");
    let mut args = vec!["trace", "--plan", plan_path.to_str().unwrap()];
    args.extend(extra);
    let output = Cli::on(dir).run(&args);
    (Some(output.code), output.stdout, output.stderr)
}

#[specforge_test(requirement = "FEATURE-130")]
fn trace_plan_exits_by_the_plan_verdict() {
    let dir = TestProject::new().file(
        "main.spec",
        r#"
feature alpha "A" { problem "p" solution "s" }
behavior beta "B" { contract "first" features [alpha] }
"#,
    );
    let entry = |id: &str| format!(r#"{{"entity_id":"{id}","action":"implement"}}"#);
    let plan = |ids: &[&str]| {
        let entries: Vec<String> = ids.iter().map(|id| entry(id)).collect();
        format!(r#"{{"plan_id":"p","entries":[{}]}}"#, entries.join(","))
    };

    assert_eq!(trace_plan(&dir, &plan(&["alpha"]), &[]).0, Some(0));
    assert_eq!(trace_plan(&dir, &plan(&["ghost"]), &[]).0, Some(1));
    // beta depends on alpha: alpha first.
    assert_eq!(trace_plan(&dir, &plan(&["alpha", "beta"]), &[]).0, Some(0));
    assert_eq!(trace_plan(&dir, &plan(&["beta", "alpha"]), &[]).0, Some(1));

    // The human text ends with the verdict.
    let (_, stdout, _) = trace_plan(&dir, &plan(&["alpha"]), &["--format", "human"]);
    assert_eq!(
        stdout.lines().last(),
        Some("plan check: passed"),
        "{stdout}"
    );

    // A file that is not an AgentPlan, or is not there, is the command line's refusal.
    let (code, _, stderr) = trace_plan(&dir, r#"{"entries": []}"#, &[]);
    assert_eq!(code, Some(2));
    assert!(
        stderr.contains("plan must be an AgentPlan: plan: missing required plan_id"),
        "{stderr}"
    );
    let missing = dir.root().join("missing.json");
    let output = Cli::on(&dir).run(&["trace", "--plan", missing.to_str().unwrap()]);
    assert_eq!(output.code, 2);
    assert!(output.stderr.contains("cannot read"));
    // It conflicts with an entity.
    let plan_path = dir.root().join("plan.json");
    let output = Cli::on(&dir).run(&["trace", "alpha", "--plan", plan_path.to_str().unwrap()]);
    assert_eq!(output.code, 2);
}

#[specforge_test(requirement = "FEATURE-130")]
fn trace_plan_passes_two_mutually_dependent_phases_in_either_order() {
    let dir = TestProject::new().enabling(&specs::GSD).file(
        "main.spec",
        r#"
milestone v1 "First release" {
}

phase 01 "Orders" {
    milestone        v1
    slug             "orders"
    goal             "Orders hold items"
    depends_on       [02]
    success_criteria ["An order lists its items", "An empty order is refused"]
}

phase 02 "Items" {
    milestone        v1
    slug             "items"
    goal             "Items name their order"
    depends_on       [01]
    success_criteria ["An item names its order", "A quantity is counted"]
}
"#,
    );
    let plan = |ids: [&str; 2]| {
        let entries: Vec<String> = ids
            .iter()
            .map(|id| format!(r#"{{"entity_id":"{id}","action":"implement"}}"#))
            .collect();
        format!(r#"{{"plan_id":"p","entries":[{}]}}"#, entries.join(","))
    };

    assert_eq!(trace_plan(&dir, &plan(["v1/01", "v1/02"]), &[]).0, Some(0));
    assert_eq!(trace_plan(&dir, &plan(["v1/02", "v1/01"]), &[]).0, Some(0));
}

#[specforge_test(requirement = "FEATURE-130")]
fn trace_human_marks_missing_links() {
    let dir = TestProject::new()
        .enabling(&specs::GSD)
        .file("main.spec", specs::UNLINKED);

    let output = Cli::on(&dir)
        .run(&["trace", "pay_once", "--format", "human"])
        .exits(0);
    assert_eq!(
        output.stdout,
        concat!(
            "v1/01/pay_once [decision]\n",
            "  upstream:\n",
            "    (none)\n",
            "  downstream:\n",
            "    -phase-> v1/01 [phase] (depth 1)\n",
            "    -requirements-> PAY-01 [requirement] (depth 2)\n",
            "    -milestone-> v1 [milestone] (depth 2)\n",
            "  missing:\n",
            "    MISSING v1/01/pay_once -plan-> [plan] (depth 1)\n",
        )
    );

    // A chain with nothing missing has no missing section.
    let output = Cli::on(&dir)
        .run(&["trace", "v1/01", "--format", "human"])
        .exits(0);
    let text = &output.stdout;
    assert!(text.starts_with("v1/01 [phase]\n"), "{text}");
    assert!(!text.contains("MISSING"), "{text}");
}

#[specforge_test(requirement = "FEATURE-129")]
fn a_route_no_extension_declares_is_refused() {
    let dir = TestProject::new()
        .without_config()
        .files(&[("main.spec", SPEC_CONTENT)]);
    let json = Cli::on(&dir).run(&["trace", "alpha", "--route", "nope"]);
    assert_eq!(json.code, 1, "{}", json.stderr);
    let refusal: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(refusal["code"], "unknown_route", "{refusal}");
    let human = Cli::on(&dir).run(&["trace", "alpha", "--route", "nope", "--format", "human"]);
    assert_eq!(human.code, 1);
    assert!(
        human.stderr.contains("Unknown route 'nope'"),
        "{}",
        human.stderr
    );
}

#[specforge_test(requirement = "FEATURE-129")]
fn reach_is_the_generic_chain() {
    let dir = TestProject::new()
        .without_config()
        .files(&[("main.spec", SPEC_CONTENT)]);
    let reach = Cli::on(&dir).run(&["trace", "alpha", "--reach", "--format", "json"]);
    let declared = Cli::on(&dir).run(&["trace", "alpha", "--format", "json"]);
    assert_eq!(reach.code, 0, "{}", reach.stderr);
    assert_eq!(reach.stdout, declared.stdout);
}

#[test]
fn route_and_plan_conflict() {
    let dir = TestProject::new()
        .without_config()
        .files(&[("main.spec", SPEC_CONTENT), ("plan.json", "{}")]);
    let plan = dir.root().join("plan.json");
    let output = Cli::on(&dir).run(&["trace", "--route", "x", "--plan", plan.to_str().unwrap()]);
    assert_eq!(output.code, 2, "{}", output.stderr);
}

#[test]
fn partial_and_reach_conflict() {
    let dir = TestProject::new()
        .without_config()
        .files(&[("main.spec", SPEC_CONTENT)]);
    let output = Cli::on(&dir).run(&["trace", "alpha", "--reach", "--partial"]);
    assert_eq!(output.code, 2, "{}", output.stderr);
}

#[specforge_test(requirement = "FEATURE-129")]
fn trace_in_prints_each_route_start_within_the_entity() {
    let dir = TestProject::new()
        .without_config()
        .files(&[("main.spec", SPEC_CONTENT)]);
    let human = Cli::on(&dir).run(&["trace", "--in", "alpha", "--format", "human"]);
    assert_eq!(human.code, 0, "{}", human.stderr);
    let text = &human.stdout;
    assert!(text.starts_with("alpha [behavior]\n"), "{text}");
    assert!(text.contains("\ngamma [feature]\n"), "{text}");
    // beta names gamma, two references from alpha: not within it.
    assert!(!text.contains("\nbeta [behavior]\n"), "{text}");
    let both = Cli::on(&dir).run(&["trace", "alpha", "--in", "gamma"]);
    assert_eq!(both.code, 2, "{}", both.stderr);
}
