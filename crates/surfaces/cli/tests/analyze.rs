// `specforge analyze` — end-to-end tests against the real binary.

use std::path::Path;

use crate::support::{Cli, TestProject};
use serde_json::Value;
use specforge_test_macros::test as specforge_test;

/// Scaffold a minimal project with the formal and testing extensions
/// installed and the given main.spec content.
fn project(spec: &str) -> TestProject {
    TestProject::new()
        .raw_config(r#"{"extensions": ["@specforge/formal", "@specforge/testing"]}"#)
        .file("main.spec", spec)
}

/// The coverage pass report (owned by @specforge/testing, ADR 0002).
fn coverage(doc: &serde_json::Value) -> &serde_json::Value {
    doc["passes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pass"] == "@specforge/testing:coverage")
        .unwrap_or_else(|| panic!("no coverage pass in {doc}"))
}

fn json_body(dir: &TestProject, extra_args: &[&str]) -> (serde_json::Value, i32) {
    let mut args = vec!["analyze", "--format", "json"];
    args.extend(extra_args);
    let output = Cli::on(dir).command(&args).output().unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    (doc, output.status.code().unwrap_or(-1))
}

#[test]
fn analyze_clean_project_exits_zero() {
    let dir = project(
        "invariant i1 \"Has obligations\" {\n  guarantee \"always holds\"\n  risk low\n  verify property \"i1 holds under all inputs\"\n}\n",
    );
    let (doc, code) = json_body(&dir, &[]);
    assert_eq!(code, 0, "clean project must exit 0: {doc}");
    assert_eq!(doc["ok"], true);

    let summary = &coverage(&doc)["summary"];
    assert_eq!(summary["invariants"][0]["risk"], "low");
    assert_eq!(summary["invariants"][0]["total"], 1);
    assert_eq!(summary["invariants"][0]["without_obligations"], 0);
    assert_eq!(summary["obligations"], 1);
}

// Findings follow check's colour rule, on stdout: plain into a pipe,
// colour-coded when forced, and NO_COLOR wins over forcing.
#[test]
fn analyze_colours_findings_only_when_asked() {
    let dir =
        project("invariant bad \"Never verified\" {\n  guarantee \"nothing\"\n  risk high\n}\n");
    let stdout = |no_color: Option<&str>, force: Option<&str>| {
        let mut cli = Cli::on(&dir);
        if let Some(v) = no_color {
            cli = cli.env("NO_COLOR", v);
        }
        if let Some(v) = force {
            cli = cli.env("CLICOLOR_FORCE", v);
        }
        let output = cli.command(&["analyze"]).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stdout).unwrap()
    };

    let plain = stdout(None, None);
    assert!(!plain.contains('\x1b'), "{plain:?}");
    assert!(plain.contains("\n[A002] Error: "), "{plain:?}");

    let colored = stdout(None, Some("1"));
    assert!(
        colored.contains("\n\x1b[31m[A002] Error:\x1b[0m "),
        "{colored:?}"
    );

    assert_eq!(stdout(Some("1"), Some("1")), plain);
}

// The host never promotes a stray test record (W097), so the prove pass's
// W098, which it adds whenever z3 does not run, carries the strict rule.
#[cfg(unix)]
#[test]
fn analyze_strict_promotes_the_prove_warning() {
    let dir = gsd_project();
    let absent = crate::toolchain::z3_absent();
    // Without --strict: W098 is a warning, exit 0.
    let (prove, code) = prove_report(&dir, &absent, &[]);
    assert!(
        prove["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["code"] == "W098"),
        "{prove}"
    );
    assert_eq!(code, Some(0), "warning alone must not fail: {prove}");

    // With --strict: the warning promotes to an error.
    let (_, code) = prove_report(&dir, &absent, &["--strict"]);
    assert_eq!(code, Some(1), "--strict must promote W098: {code:?}");
}

// A refusal runs no pass: an unknown name exits 2 and lists the passes there are.
#[test]
fn analyze_unknown_pass_exits_two() {
    let dir = gsd_project();
    let output = Cli::on(&dir)
        .command(&["analyze", "nonsense"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(available_passes(&stderr), "(available: all, contracts)");
}

#[test]
fn analyze_single_pass_selection() {
    let dir = project(
        "invariant only \"Only coverage\" {\n  guarantee \"g\"\n  risk low\n  verify unit \"u1\"\n}\n",
    );
    let output = Cli::on(&dir)
        .command(&["analyze", "@specforge/testing:coverage", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let passes = doc["passes"].as_array().unwrap();
    assert_eq!(passes.len(), 1, "only the requested pass runs");
    assert_eq!(passes[0]["pass"], "@specforge/testing:coverage");
}

/// The `available: …` list of an unknown-pass refusal.
fn available_passes(message: &str) -> &str {
    let start = message
        .find("(available: ")
        .unwrap_or_else(|| panic!("no available list: {message}"));
    message[start..].trim_end()
}

// Analysis passes are an open set: the CLI takes any name and relays the
// operation's refusal, so it runs and refuses what MCP does (ADR 0027 D6).
#[specforge_test(requirement = "FEATURE-001")]
fn the_cli_runs_a_pass_an_extension_declares_on_its_own_project() {
    let tmp = TestProject::new()
        .raw_config(r#"{"name":"repro","version":"0.1.0","spec_root":"spec","extensions":["@specforge/software","@specforge/testing"]}"#)
        .file("spec/main.spec", "behavior alpha \"Alpha\" {\n  contract \"The system MUST do alpha\"\n  verify unit \"alpha works\"\n}\n");

    let (doc, code) = json_body(&tmp, &["@specforge/testing:coverage"]);
    assert_eq!(code, 0, "{doc}");
    let passes: Vec<&str> = doc["passes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["pass"].as_str().unwrap())
        .collect();
    assert_eq!(passes, ["@specforge/testing:coverage"], "{doc}");
}

#[specforge_test(requirement = "FEATURE-001")]
#[specforge_test(requirement = "FEATURE-064")]
fn the_cli_runs_a_pass_an_extension_declares() {
    let tmp = TestProject::copy_of(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/read_views/rv1"),
    );

    let refused = Cli::on(&tmp)
        .command(&["analyze", "nosuch"])
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(
        stderr.trim_end(),
        "error[unknown_pass]: Unknown analysis pass 'nosuch' (available: all, contracts)"
    );

    // MCP lists the same passes for the same project.
    let mcp = crate::support::pairing::mcp_calls(
        &mut crate::support::pairing::served(tmp),
        &[serde_json::json!({"name": "specforge.analyze", "arguments": {"pass": "nosuch"}})],
    );
    let message = mcp[0]["isError"]["message"].as_str().unwrap();
    assert_eq!(available_passes(message), available_passes(&stderr));
}

/// One milestone, one phase with two success criteria (no gsd/W103) holding the one requirement
/// (no gsd/E101). It declares no bound: the z3 tests only need the prove pass to probe the solver.
fn gsd_project() -> TestProject {
    TestProject::new()
        .raw_config(r#"{"extensions": ["@specforge/checks", "@gsd/core"]}"#)
        .file(
            "main.spec",
            concat!(
                "requirement ALPHA-01 \"Alpha\" {\n  text \"Users need alpha\"\n  category \"c\"\n  tier v1\n}\n\n",
                "milestone v1.0 \"One\" {\n}\n\n",
                "phase 01 \"Alpha\" {\n  milestone v1.0\n  slug \"alpha\"\n  goal \"Alpha works\"\n",
                "  requirements [ALPHA-01]\n  success_criteria [\"Alpha starts\", \"Alpha stops\"]\n}\n",
            ),
        )
}

/// The prove pass's report from `analyze --prove --format json` with `path` as PATH.
fn prove_report(dir: &TestProject, path: &Path, extra: &[&str]) -> (Value, Option<i32>) {
    let mut args = vec!["analyze", "--prove", "--format", "json"];
    args.extend(extra);
    let output = Cli::on(dir)
        .env("PATH", path)
        .command(&args)
        .output()
        .unwrap();
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    let prove = doc["passes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pass"] == "prove")
        .unwrap_or_else(|| panic!("no prove pass in {doc}"))
        .clone();
    (prove, output.status.code())
}

#[cfg(unix)]
#[test]
fn a_z3_that_does_not_run_says_why() {
    let dir = gsd_project();
    let (prove, code) = prove_report(&dir, &crate::toolchain::z3_broken(), &[]);
    assert_eq!(code, Some(0));
    assert_eq!(
        prove["findings"][0]["message"],
        "the SMT solver z3 does not run (`z3 --version` exited with status 1): `specforge analyze --prove` skips its consistency and entailment checks"
    );
    assert!(prove["summary"]["solver"].is_null(), "{prove}");
}

#[cfg(unix)]
#[specforge_test_macros::test(requirement = "FEATURE-124")]
fn analyze_prove_without_z3_is_one_w098_and_strict_fails() {
    let dir = gsd_project();
    let (prove, code) = prove_report(&dir, &crate::toolchain::z3_absent(), &[]);
    assert_eq!(code, Some(0));
    let findings = prove["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{prove}");
    assert_eq!(findings[0]["code"], "W098");
    assert_eq!(
        findings[0]["message"],
        "the SMT solver z3 is not on PATH: `specforge analyze --prove` skips its consistency and entailment checks"
    );
    assert_eq!(prove["summary"]["solver_available"], false);

    let (_, strict) = prove_report(&dir, &crate::toolchain::z3_absent(), &["--strict"]);
    assert_eq!(strict, Some(1));
}

#[cfg(unix)]
#[specforge_test_macros::test(requirement = "FEATURE-124")]
fn doctor_answers_within_the_probe_timeout_when_z3_hangs() {
    let dir = gsd_project();
    let started = std::time::Instant::now();
    let out = Cli::on(&dir)
        .command(&["doctor", "--format", "json"])
        .env("PATH", crate::toolchain::z3_hung())
        .output()
        .unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(15),
        "{:?}",
        started.elapsed()
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let toolchain = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["about"] == "toolchain")
        .expect("a toolchain finding");
    assert_eq!(toolchain["code"], "W098");
    assert!(
        toolchain["check"]
            .as_str()
            .unwrap()
            .contains("did not answer within 5s"),
        "{toolchain}"
    );
}

#[cfg(unix)]
#[specforge_test_macros::test(requirement = "FEATURE-021")]
fn doctor_states_the_w098_analyze_prints_when_z3_is_missing() {
    let dir = gsd_project();
    let absent = crate::toolchain::z3_absent();
    let (prove, _) = prove_report(&dir, &absent, &[]);
    let w098 = &prove["findings"][0];

    let out = Cli::on(&dir)
        .command(&["doctor", "--format", "json"])
        .env("PATH", &absent)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let toolchain = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["about"] == "toolchain")
        .expect("a toolchain finding");
    assert_eq!(toolchain["code"], "W098");
    assert_eq!(toolchain["status"], "warn");
    assert_eq!(toolchain["check"], w098["message"]);
    assert_eq!(toolchain["remediation"], w098["suggestion"]);
    assert_eq!(report["z3_available"], false);

    let human = Cli::on(&dir)
        .command(&["doctor"])
        .env("PATH", &absent)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&human.stdout);
    assert!(
        text.contains("Toolchain:\n  [WARN] [W098] the SMT solver z3 is not on PATH"),
        "{text}"
    );
    assert!(!text.contains("z3 not on PATH \u{2014}"), "{text}");
}
