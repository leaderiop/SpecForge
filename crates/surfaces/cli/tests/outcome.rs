//! How a core command ends (ADR 0029): what it prints when its
//! operation refuses, and the exit code of its verdict.
//!
//! `refusals_after` is the table of every refusal as the binary writes it
//! (it was taken before the renderer as `refusals_today`, bugs included);
//! the ticket that changes a row re-blesses the snapshot, so its diff shows
//! each user-visible change. `verdicts` pins the exit codes of the
//! commands that judge.

use std::path::Path;

use crate::support::pairing::normalized_text;
use crate::support::{Cli, TestProject};

/// An empty directory.
fn scratch() -> TestProject {
    TestProject::new().without_config()
}

/// A scratch copy of `fixtures/read_views/rv1`, optionally with a report.
fn rv1(report: Option<&str>) -> TestProject {
    let project = TestProject::copy_of(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/read_views/rv1"),
    );
    match report {
        Some(report) => project.file("specforge-report.json", report),
        None => project,
    }
}

/// What one command printed.
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn run_in(project: &TestProject, args: &[&str], stdin: Option<&str>) -> Run {
    let dir = project.root();
    let cli = match stdin {
        Some(text) => Cli::on(project).stdin(text),
        None => Cli::on(project),
    };
    let out = cli.bare(args);
    let clean = |text: &str| normalized_text(text, dir);
    Run {
        code: out.code,
        stdout: clean(&out.stdout),
        stderr: clean(&out.stderr),
    }
}

/// One row of the table: `label | command`, then exit, stdout, stderr.
fn row(label: &str, args: &[&str], run: &Run) -> String {
    format!(
        "{label} | specforge {}\nexit {}\n-- stdout:\n{}-- stderr:\n{}\n",
        args.join(" "),
        run.code,
        run.stdout,
        run.stderr
    )
}

#[specforge_test_macros::test(requirement = "FEATURE-006")]
fn refusals_after() {
    let mut table = String::new();
    let mut add = |label: &str, dir: &TestProject, args: &[&str]| {
        let run = run_in(dir, args, None);
        table.push_str(&row(label, args, &run));
    };

    // C1 and C2 were `stats` on the broken report: stats reads no report now (ADR 0394 D5).
    let broken = rv1(Some("{"));
    add("C3", &broken, &["analyze", "--format", "json"]);
    let project = rv1(None);
    add("C4", &project, &["analyze", "nope"]);
    add("C5", &project, &["trace", "nope", "--format", "json"]);
    add("C6", &project, &["migrate", "--target-version", "9.9"]);
    add(
        "C7",
        &project,
        &["migrate", "--target-version", "9.9", "--format", "json"],
    );
    add("C8", &project, &["schema", "--kind", "requirment"]);
    add("C9", &project, &["export", "--scope", "nope"]);
    let empty = scratch();
    add("C10", &empty, &["init", "--name", "a", "--format", "json"]);
    let loose = scratch();
    add(
        "C11",
        &loose,
        &["collect", "--path", ".", "--format", "json"],
    );
    add(
        "C12",
        &project,
        &["add", "@specforge/nope", "--format", "json"],
    );

    insta::assert_snapshot!("refusals_after", table);
}

const MESSY: &str =
    "requirement messy \"Messy\" {\ntext \"The system MUST work\"\ncategory \"Core\"\ntier v2\n}\n";
/// A region the formatter cannot parse and keeps as written (W142).
const REGION: &str = "requirement broken \"Broken\" {\n  @@@ ]]\n}\n";

#[test]
fn verdicts() {
    let exit = |dir: &TestProject, args: &[&str]| run_in(dir, args, None).code;

    let messy = rv1(None);
    messy.write("spec/messy.spec", MESSY);
    let check = exit(&messy, &["format", "--check"]);
    let diff = exit(&messy, &["format", "--diff"]);
    let write = exit(&messy, &["format"]);

    let region = rv1(None);
    region.write("spec/region.spec", REGION);
    let region_write = exit(&region, &["format"]);
    let region_stdin = run_in(&region, &["format", "--stdin"], Some(REGION)).code;

    let bad_header = rv1(None);
    bad_header.write(
        "spec/bad.spec",
        "// specforge-format: 99.0\nrequirement bad \"Bad\" {\n}\n",
    );
    let migrate_fails = exit(&bad_header, &["migrate"]);

    let old = rv1(None);
    old.write("spec/old.spec",
        "// specforge-format: 0.1\nrequirement old_one \"Old\" {\n  text \"The system MUST work\"\n  category \"Core\"\n  tier v2\n}\n",
    );
    let migrate_dry_run = exit(&old, &["migrate", "--dry-run"]);

    let dangling = rv1(None);
    dangling.write("spec/dangling.spec",
        "phase 02 \"D\" {\n  milestone v1.0\n  slug \"d\"\n  goal \"D\"\n  requirements [missing]\n  success_criteria [\"One\", \"Two\"]\n}\n",
    );
    let check_fails = exit(&dangling, &["check"]);

    let doctor_fails = rv1(None);
    doctor_fails.write(
        "specforge.json",
        r#"{"name":"d","version":"0.1.0","extensions":["@acme/missing"]}"#,
    );
    let doctor_exit = exit(&doctor_fails, &["doctor"]);
    let explain_unknown = exit(&old, &["explain", "ZZZ9"]);
    let none = scratch();
    let wasm = none.root().join("none.wasm");
    std::fs::write(&wasm, b"nope").unwrap();
    let validate_none = exit(
        &none,
        &["extension", "validate", "--dir", wasm.to_str().unwrap()],
    );

    for (what, got, expected) in [
        ("doctor, an E028", doctor_exit, 1),
        ("explain ZZZ9", explain_unknown, 1),
        (
            "extension validate, a binary that is none",
            validate_none,
            1,
        ),
        ("format --check, a change", check, 1),
        ("format --diff, a change", diff, 0),
        ("format, a change", write, 0),
        ("format, a W142 region", region_write, 1),
        ("format --stdin, a W142 region", region_stdin, 1),
        ("migrate, a 99.0 header", migrate_fails, 1),
        ("migrate --dry-run, a 0.1 header", migrate_dry_run, 0),
        ("check, an E003", check_fails, 1),
    ] {
        assert_eq!(got, expected, "{what}");
    }
}

/// The refusals that print the error document under JSON output, with the
/// code each carries: stdout holds one document, stderr nothing.
#[specforge_test_macros::test(requirement = "FEATURE-006")]
fn json_refusals_are_the_error_document() {
    let broken = rv1(Some("{"));
    let project = rv1(None);
    let empty = scratch();
    let rows: [(&TestProject, &[&str], &str); 4] = [
        (&project, &["trace", "nope", "--format", "json"], "E003"),
        (&broken, &["analyze", "--format", "json"], "E045"),
        (
            &project,
            &["migrate", "--target-version", "9.9", "--format", "json"],
            "E019",
        ),
        (
            &empty,
            &["init", "--name", "a", "--format", "json"],
            "invalid_name",
        ),
    ];
    for (dir, args, code) in rows {
        let run = run_in(dir, args, None);
        let document: serde_json::Value = serde_json::from_str(&run.stdout)
            .unwrap_or_else(|e| panic!("{args:?}: stdout is no document ({e}): {}", run.stdout));
        assert_eq!(document["code"], code, "{args:?}: {document}");
        assert!(document["error"].is_string(), "{args:?}: {document}");
        assert_eq!(run.stderr, "", "{args:?}: nothing on stderr");
    }
}

/// `analyze` measures: a refusal means it could not judge the project, exit
/// 2 (an unusable report, an unknown pass); every other command here refuses
/// with exit 1. `stats` measures too, but its only refusal is a project it
/// cannot compile: it reads no test report, so it exits 0 beside a broken one.
#[specforge_test_macros::test(requirement = "FEATURE-006")]
fn measuring_commands_exit_two_on_refusal() {
    let broken = rv1(Some("{"));
    let project = rv1(None);

    for args in [&["analyze"][..], &["analyze", "nope"]] {
        let dir = if args == ["analyze", "nope"] {
            &project
        } else {
            &broken
        };
        assert_eq!(run_in(dir, args, None).code, 2, "{args:?}");
    }
    for args in [&["trace", "nope"][..], &["schema", "--kind", "requirment"]] {
        assert_eq!(run_in(&project, args, None).code, 1, "{args:?}");
    }
    assert_eq!(run_in(&project, &["stats"], None).code, 0);
    assert_eq!(run_in(&broken, &["stats"], None).code, 0);
}

/// `review` and `query --include-coverage` read no report (ADR 0394 D5): an unreadable one fails neither.
#[specforge_test_macros::test(requirement = "FEATURE-001")]
#[specforge_test_macros::test(requirement = "FEATURE-025")]
fn review_and_query_read_no_report() {
    let broken = rv1(Some("{"));

    let review = run_in(&broken, &["review"], None);
    assert_eq!(review.code, 0, "{}", review.stderr);

    let query = run_in(&broken, &["query", "alpha", "--include-coverage"], None);
    assert_eq!(query.code, 0, "{}", query.stderr);
}

#[specforge_test_macros::test(requirement = "FEATURE-006")]
fn collect_outside_a_project_is_no_project() {
    let loose = scratch();

    let run = run_in(
        &loose,
        &["collect", "--path", ".", "--format", "json"],
        None,
    );

    assert_eq!(run.code, 1);
    let document: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    assert_eq!(document["code"], "no_project", "{document}");
    let human = run_in(&loose, &["collect", "--path", "."], None);
    assert!(
        human.stderr.starts_with("error[no_project]:"),
        "{}",
        human.stderr
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-006")]
fn an_unknown_explain_code_is_a_refusal() {
    let dir = scratch();

    let run = run_in(&dir, &["explain", "ZZZ9"], None);

    assert_eq!(run.code, 1);
    assert!(
        run.stderr.starts_with(
            "error[unknown_code]: unknown diagnostic code: ZZZ9\n  hint: codes are E###"
        ),
        "{}",
        run.stderr
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-006")]
fn collect_from_a_sub_path_finds_its_project() {
    // `collect` finds the project from a sub-path: its history collector runs
    // and fails outside a git repository (E028), not for want of a project.
    let project = rv1(None);
    let sub = project.root().join("spec");

    let run = run_in(
        &project,
        &["collect", "--no-run", "--path", sub.to_str().unwrap()],
        None,
    );

    assert_eq!(run.code, 1, "{}", run.stderr);
    assert!(
        run.stderr.contains("E028") && run.stderr.contains("'@gsd/core'"),
        "{}",
        run.stderr
    );
    assert!(!run.stderr.contains("no_project"), "{}", run.stderr);
}

/// A fixed-format command's stdout is its document or nothing (output.spec, report_command_outcome).
#[specforge_test_macros::test(requirement = "FEATURE-006")]
fn a_fixed_format_refusal_is_on_stderr_under_every_format() {
    let project = rv1(None);
    let rows: [(&[&str], &str); 11] = [
        (&["export", "--scope", "nope"], "E003"),
        (&["export", "--format", "json", "--scope", "nope"], "E003"),
        (
            &["export", "--format", "context", "--scope", "nope"],
            "E003",
        ),
        (&["export", "--format", "brief", "--scope", "nope"], "E003"),
        (&["export", "--format", "dot", "--scope", "nope"], "E003"),
        (
            &["export", "--format", "markdown", "--scope", "nope"],
            "E003",
        ),
        (&["query", "nope", "--format", "json"], "E003"),
        (&["schema", "--kind", "nope"], "unknown_kind"),
        (
            &["model", "--format", "json", "--root", "nope"],
            "unknown_kind",
        ),
        (
            &["model", "--format", "json", "--extension", "nope"],
            "extension_not_found",
        ),
        (
            &["outline", "--format", "json", "--path", "nope"],
            "file_not_found",
        ),
    ];
    for (args, code) in rows {
        let run = run_in(&project, args, None);
        assert_eq!(run.code, 1, "{args:?}: {}", run.stderr);
        assert_eq!(run.stdout, "", "{args:?}: nothing on stdout");
        assert!(
            run.stderr.starts_with(&format!("error[{code}]")),
            "{args:?}: {}",
            run.stderr
        );
    }
}
