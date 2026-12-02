//! The typed-edit verbs (`new`, `set`, `unset`, `link`, `unlink`, `delete`) on a copy of the todo-app example's
//! `@gsd/core` requirements: each writes the canonical form, a refused edit writes nothing, all it writes is
//! format-clean (ADR 0151).
//!
//! The example is read where it lives, not from a frozen copy, on purpose: these tests pin its text (`TASK-03`'s
//! block, lines of `spec/project.spec`), and so do the previews (`planned`), so an edit to the example moves them in
//! the same change.

use crate::support::{Cli, Run, TestProject};
use specforge_test_macros::test as specforge_test;

const PROJECT: &str = "spec/project.spec";
const ROADMAP: &str = "spec/roadmap.spec";

fn todo() -> TestProject {
    TestProject::copy_of(specforge_repo_root::repo_root().join("examples/todo-app"))
}

/// The todo-app with a roadmap: milestone `v1.0` and phase `01` holding the seven `v1` requirements (a `v1`
/// requirement is in exactly one phase, gsd/E101), plus `TASK-04`, a `v2` requirement in no phase yet.
pub(crate) fn planned() -> TestProject {
    let project = todo();
    sf(
        &project,
        &[
            "new",
            "requirement",
            "TASK-04",
            "Archive a task",
            "--in",
            PROJECT,
            "--category",
            "Tasks",
            "--tier",
            "v2",
            "--text",
            "An archived task MUST NOT be listed.",
        ],
    )
    .exits(0);
    sf(
        &project,
        &[
            "new",
            "milestone",
            "v1.0",
            "First release",
            "--in",
            ROADMAP,
            "--goal",
            "Tasks work end to end",
        ],
    )
    .exits(0);
    sf(
        &project,
        &[
            "new",
            "phase",
            "01",
            "Tasks",
            "--in",
            ROADMAP,
            "--milestone",
            "v1.0",
            "--slug",
            "tasks",
            "--goal",
            "Tasks are created, completed and listed",
            "--requirements",
            "FEATURE-01,INVARIANT-01,INVARIANT-02,PERFORMANCE-01,TASK-01,TASK-02,TASK-03",
            "--success_criteria",
            "a task is created",
            "--success_criteria",
            "a task is completed",
        ],
    )
    .exits(0);
    project
}

fn sf(project: &TestProject, args: &[&str]) -> Run {
    Cli::on(project).run(args)
}

fn assert_format_clean(project: &TestProject) {
    let check = sf(project, &["format", "--check"]);
    assert_eq!(check.code, 0, "format --check\n{}", check.stdout);
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_writes_the_canonical_block() {
    let project = todo();
    let before = project.read(PROJECT);
    sf(
        &project,
        &[
            "new",
            "requirement",
            "TASK-04",
            "Archive a task",
            "--in",
            "spec/project.spec",
            "--tier",
            "v1",
            "--category",
            "Tasks",
            "--text",
            "Archiving a done task MUST hide it from the list of open tasks.",
        ],
    )
    .exits(0);
    // The fields in the kind's declared order (text, category, tier), not in the order they were given.
    let block = r#"
requirement TASK-04 "Archive a task" {
  text     "Archiving a done task MUST hide it from the list of open tasks."
  category "Tasks"
  tier     v1
}
"#;
    assert_eq!(project.read(PROJECT), format!("{before}{block}"));
    assert_format_clean(&project);
}

#[specforge_test_macros::test(requirement = "FEATURE-131")]
fn new_in_a_spelling_of_an_existing_file_adds_to_it() {
    let project = todo();
    let before = project.read(PROJECT);
    sf(
        &project,
        &[
            "new",
            "requirement",
            "TASK-04",
            "Archive a task",
            "--in",
            "./spec/project.spec",
            "--category",
            "Tasks",
            "--tier",
            "v1",
            "--text",
            "The system MUST archive a done task.",
        ],
    )
    .exits(0);
    let after = project.read(PROJECT);
    assert!(after.starts_with(&before), "the file as it was comes first");
    assert!(
        after.contains("requirement TASK-04 \"Archive a task\" {"),
        "{after}"
    );
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_in_a_spec_root_spelling_is_refused_with_no_suggestion() {
    let project = todo();
    let before = project.read(PROJECT);
    let run = sf(
        &project,
        &[
            "new",
            "requirement",
            "TASK-04",
            "Archive a task",
            "--in",
            "project.spec",
            "--category",
            "Tasks",
            "--tier",
            "v1",
            "--text",
            "The system MUST archive a done task.",
        ],
    )
    .exits(1);
    assert!(run.stderr.contains("error[not_a_source]"), "{}", run.stderr);
    assert!(!run.stderr.contains("hint:"), "{}", run.stderr);
    assert_eq!(project.read(PROJECT), before);
    assert!(!project.root().join("project.spec").exists());
}

#[specforge_test(requirement = "FEATURE-131")]
fn link_unset_and_a_new_field_are_laid_out_by_the_formatter() {
    let project = planned();
    sf(
        &project,
        &[
            "new",
            "phase",
            "02",
            "Archive",
            "--in",
            ROADMAP,
            "--milestone",
            "v1.0",
            "--slug",
            "archive",
            "--goal",
            "Archived tasks are hidden",
            "--depends_on",
            "01",
            "--success_criteria",
            "a task is archived",
            "--success_criteria",
            "an archived task is not listed",
        ],
    )
    .exits(0);
    // Unsetting a required field fires E006, so nothing is written; an optional one goes with nothing to report.
    let required = sf(&project, &["unset", "02", "goal"]).exits(1);
    assert!(
        required
            .stderr
            .contains("phase 'v1.0/02' is missing required field 'goal'"),
        "{}",
        required.stderr
    );
    let unset = sf(&project, &["unset", "02", "depends_on"]).exits(0);
    assert!(unset.stderr.is_empty(), "{}", unset.stderr);
    sf(&project, &["link", "02", "requirements", "TASK-04"]).exits(0);
    let text = project.read(ROADMAP);
    assert!(!text.contains("depends_on"), "{text}");
    assert!(
        text.contains(
            "  goal             \"Archived tasks are hidden\"\n  requirements     [TASK-04]\n  success_criteria"
        ),
        "{text}"
    );
    assert_format_clean(&project);
}

#[specforge_test(requirement = "FEATURE-131")]
fn a_dangling_link_is_e080_and_writes_nothing() {
    let project = planned();
    let before = project.read(ROADMAP);
    let refused = sf(
        &project,
        &["link", "01", "requirements", "TASK-99", "--format", "json"],
    );
    assert_eq!(refused.code, 1, "{}{}", refused.stdout, refused.stderr);
    assert!(refused.stdout.contains("E080"), "{}", refused.stdout);
    assert!(refused.stdout.contains("TASK-99"), "{}", refused.stdout);
    assert_eq!(project.read(ROADMAP), before);
}

#[specforge_test(requirement = "FEATURE-131")]
fn set_and_retitle_change_one_block() {
    let project = todo();
    let before = project.read(PROJECT);
    let unchanged = sf(&project, &["set", "TASK-03", "category", "Tasks"]).exits(0);
    assert!(
        unchanged.stdout.contains("nothing to write"),
        "{}",
        unchanged.stdout
    );
    sf(&project, &["set", "TASK-03", "--title", "List tasks"]).exits(0);
    sf(&project, &["set", "TASK-03", "tier", "v2"]).exits(0);
    let block = |title: &str, tier: &str| {
        format!("requirement TASK-03 \"{title}\" {{\n  category \"Tasks\"\n  tier     {tier}\n")
    };
    assert!(before.contains(&block("List open tasks", "v1")), "{before}");
    assert_eq!(
        project.read(PROJECT),
        before.replace(&block("List open tasks", "v1"), &block("List tasks", "v2"))
    );
    assert_format_clean(&project);
}

#[specforge_test(requirement = "FEATURE-131")]
fn delete_is_e080_until_references_are_unlinked() {
    let project = planned();
    let refused = sf(&project, &["delete", "TASK-01"]);
    assert_eq!(refused.code, 1, "{}{}", refused.stdout, refused.stderr);
    assert!(refused.stdout.contains("E080") || refused.stderr.contains("E080"));
    assert!(project.read(PROJECT).contains("requirement TASK-01"));
    assert!(project.read(ROADMAP).contains("TASK-01"));
    sf(&project, &["delete", "TASK-01", "--unlink-references"]).exits(0);
    assert!(!project.read(PROJECT).contains("requirement TASK-01"));
    assert!(!project.read(ROADMAP).contains("TASK-01"));
    assert_format_clean(&project);
}

#[specforge_test(requirement = "FEATURE-131")]
fn every_written_file_is_format_clean() {
    let project = planned();
    sf(&project, &["set", "TASK-03", "--title", "List tasks"]).exits(0);
    sf(&project, &["link", "01", "requirements", "TASK-04"]).exits(0);
    assert_format_clean(&project);
}

#[test]
fn new_lists_the_kinds_fields_in_its_help() {
    let project = todo();
    let help = sf(&project, &["new", "phase", "--help"]).exits(0);
    assert!(help.stdout.contains("--goal <VALUE>"), "{}", help.stdout);
    assert!(
        help.stdout.contains("--success_criteria <VALUE>"),
        "{}",
        help.stdout
    );
    assert!(
        help.stdout.contains("--requirements <ID,"),
        "{}",
        help.stdout
    );
    assert!(
        help.stdout
            .contains("the requirement reads its phase back as `phase`"),
        "{}",
        help.stdout
    );
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_offers_verify_only_for_a_kind_that_accepts_verify() {
    let project = todo();
    // The words of `line`, then `values` (each one word, spaces and all).
    let run = |line: &str, values: &[&str]| {
        let mut argv: Vec<&str> = line.split_whitespace().collect();
        argv.extend(values);
        sf(&project, &argv)
    };
    let offers = |kind: &str| {
        let help = run(&format!("new {kind} --help"), &[]).exits(0).stdout;
        help.lines().any(|l| l.trim_start().starts_with("--verify"))
    };
    assert!(!offers("requirement"));
    // `task` accepts no verify statement; its own `verify` field is the flag.
    assert!(offers("task"));
    let before = project.read(PROJECT);
    let refused = run(
        "new requirement AUTH-09 T --in spec/project.spec --verify x",
        &[],
    );
    assert_eq!(refused.code, 2, "{}{}", refused.stdout, refused.stderr);
    assert!(refused.stderr.contains("--verify"), "{}", refused.stderr);
    assert_eq!(project.read(PROJECT), before);
    // `task`'s `--verify` is its field, written as one, never read as an obligation.
    let plan = "--in spec/plan.spec --type execute --files_modified a.rs --objective Ship";
    run(&format!("new plan 01-01 Plan {plan}"), &[]).exits(0);
    let task = "--in spec/plan.spec --plan 01-01 --type auto --files a.rs --action Act --done Done";
    let verify = r#"[{"automated":"cargo test","fails_when":"it exits non-zero"}]"#;
    run(&format!("new task T1 Task {task} --verify"), &[verify]).exits(0);
    let written = project.read("spec/plan.spec");
    let field = r#"{ automated "cargo test" fails_when "it exits non-zero" }"#;
    assert!(written.contains(field), "{written}");
}

#[test]
fn a_misspelt_field_flag_is_a_clap_error() {
    let project = todo();
    let before = project.read(PROJECT);
    let run = sf(
        &project,
        &[
            "new",
            "requirement",
            "TASK-04",
            "Archive",
            "--in",
            "spec/project.spec",
            "--txet",
            "x",
        ],
    );
    assert_eq!(run.code, 2, "{}{}", run.stdout, run.stderr);
    assert!(
        run.stderr.contains("--text"),
        "did you mean: {}",
        run.stderr
    );
    assert_eq!(project.read(PROJECT), before);
}

#[test]
fn new_without_in_is_refused() {
    let project = todo();
    let run = sf(&project, &["new", "requirement", "TASK-04", "Archive"]);
    assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    assert!(run.stderr.contains("--in"), "{}", run.stderr);
}

#[test]
fn dry_run_prints_the_diff_and_writes_nothing() {
    let project = todo();
    let before = project.read(PROJECT);
    let run = sf(
        &project,
        &["set", "TASK-03", "--title", "List tasks", "--dry-run"],
    )
    .exits(0);
    assert!(
        run.stdout.contains("+requirement TASK-03 \"List tasks\" {"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("dry run"), "{}", run.stdout);
    assert_eq!(project.read(PROJECT), before);
}

#[test]
fn json_output_is_the_edit_report() {
    let project = planned();
    let document = Cli::on(&project).document(&["link", "01", "requirements", "TASK-04"]);
    assert_eq!(document.code, 0);
    assert_eq!(document.json["entities"], serde_json::json!(["01"]));
    assert_eq!(
        document.json["affected_files"],
        serde_json::json!(["spec/roadmap.spec"])
    );
    assert_eq!(
        document.json["files_written"],
        serde_json::json!(["spec/roadmap.spec"])
    );
    assert!(
        document.json["diff"]
            .as_str()
            .unwrap()
            .contains("+    TASK-04,")
    );
    // The phase lists the linked requirement afterwards.
    assert!(project.read(ROADMAP).contains("    TASK-04,\n  ]"));
    let preview =
        Cli::on(&project).document(&["unlink", "01", "requirements", "TASK-04", "--dry-run"]);
    assert_eq!(preview.json["dry_run"], true);
    assert!(preview.json.get("files_written").is_none());
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_sets_a_field_with_field() {
    let project = todo();
    let new = |extra: &[&str]| {
        let mut argv = vec![
            "new",
            "requirement",
            "TASK-04",
            "Archive a task",
            "--in",
            "spec/project.spec",
            "--tier",
            "v2",
        ];
        argv.extend(extra);
        sf(&project, &argv)
    };
    let before = project.read(PROJECT);
    let unknown = new(&["--field", "nope=x"]);
    assert_eq!(unknown.code, 1, "{}{}", unknown.stdout, unknown.stderr);
    assert!(unknown.stderr.contains("nope"), "{}", unknown.stderr);
    let twice = new(&["--field", "category=Tasks", "--category", "Tasks"]);
    assert_eq!(twice.code, 1, "{}{}", twice.stdout, twice.stderr);
    assert!(twice.stderr.contains("given twice"), "{}", twice.stderr);
    assert_eq!(project.read(PROJECT), before, "a refusal writes nothing");
    new(&[
        "--field",
        "category=Tasks",
        "--field",
        "text=When asked, the system MUST archive the task.",
    ])
    .exits(0);
    let written = project.read(PROJECT);
    assert!(written.contains("category \"Tasks\""), "{written}");
    assert!(written.contains("MUST archive the task"), "{written}");
}

#[test]
fn a_field_named_like_an_option_of_new_is_set_with_field() {
    let project = todo();
    let schema = sf(&project, &["schema", "--no-edges"]).exits(0).json();
    let mut shadowed = 0;
    for kind in schema["entity_kinds"].as_array().unwrap() {
        let name = kind["name"].as_str().unwrap();
        for field in kind["fields"].as_array().unwrap() {
            let field = field["name"].as_str().unwrap();
            if ![
                "in", "field", "path", "format", "dry_run", "help", "revision",
            ]
            .contains(&field)
            {
                continue;
            }
            shadowed += 1;
            let help = sf(&project, &["new", name, "--help"]).exits(0);
            let hint = help
                .stdout
                .lines()
                .find(|line| line.contains(": no flag of new"))
                .unwrap_or_else(|| panic!("{name} --help names no hint for '{field}'"));
            let listed = hint.split(':').next().unwrap();
            assert!(listed.split(", ").any(|f| f == field), "{name}: {hint}");
            assert!(hint.contains("`--field "), "{name}: {hint}");
        }
    }
    assert!(
        shadowed > 0,
        "no loaded kind declares a field named like an option"
    );
}

#[test]
fn link_on_the_other_side_is_refused_naming_the_owning_field() {
    let project = planned();
    let before = project.read(PROJECT);
    let document = Cli::on(&project).document(&["link", "TASK-04", "phase", "01"]);
    assert_eq!(document.code, 1, "{}", document.json);
    assert_eq!(document.json["code"], "other_side", "{}", document.json);
    assert_eq!(project.read(PROJECT), before);
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_with_path_after_the_kind_reads_that_projects_fields() {
    let project = todo();
    let outside = tempfile::TempDir::new().unwrap();
    let run = Cli::on(&project).in_dir(outside.path()).run(&[
        "new",
        "requirement",
        "TASK-04",
        "Archive a task",
        "--in",
        "spec/project.spec",
        "--category",
        "Tasks",
        "--tier",
        "v1",
        "--text",
        "When asked, the system MUST archive.",
        "--dry-run",
    ]);
    assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    assert!(
        run.stdout
            .contains("+requirement TASK-04 \"Archive a task\" {"),
        "{}",
        run.stdout
    );
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_given_one_value_field_twice_is_refused() {
    let project = todo();
    let run = sf(
        &project,
        &[
            "new",
            "requirement",
            "TASK-04",
            "Archive",
            "--in",
            "spec/project.spec",
            "--text",
            "first",
            "--text",
            "second",
            "--dry-run",
        ],
    );
    assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    assert!(run.stderr.contains("takes one text"), "{}", run.stderr);
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_of_an_unknown_kind_is_refused_as_unknown_kind() {
    let project = todo();
    let before = project.read("spec/project.spec");
    let run = sf(
        &project,
        &[
            "new",
            "requirment",
            "TASK-04",
            "Archive",
            "--in",
            "spec/project.spec",
            "--text",
            "x",
        ],
    );
    assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    assert!(run.stderr.contains("unknown_kind"), "{}", run.stderr);
    assert!(
        run.stderr.contains("did you mean 'requirement'?"),
        "{}",
        run.stderr
    );
    assert_eq!(
        project.read("spec/project.spec"),
        before,
        "a refused new writes nothing"
    );
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_help_begins_with_what_new_does() {
    let project = todo();
    let help = sf(&project, &["new", "--help"]).exits(0);
    assert_eq!(
        help.stdout.lines().next(),
        Some("Create an entity"),
        "{}",
        help.stdout
    );
}

#[specforge_test(requirement = "FEATURE-131")]
fn new_usage_names_the_program() {
    let project = todo();
    let help = sf(&project, &["new", "--help"]).exits(0);
    assert!(
        help.stdout
            .contains("Usage: specforge new [OPTIONS] [KIND]"),
        "{}",
        help.stdout
    );
    let missing = sf(&project, &["new", "requirement"]).exits(2);
    assert!(
        missing.stderr.contains("Usage: specforge new ")
            && missing.stderr.contains("<KIND> <ID> <TITLE>"),
        "{}",
        missing.stderr
    );
}

#[specforge_test(requirement = "FEATURE-131")]
fn an_option_of_new_given_twice_is_refused_wherever_it_stands() {
    let project = todo();
    let before = project.read(PROJECT);
    let twice_in = sf(
        &project,
        &[
            "new",
            "--in",
            "spec/a.spec",
            "requirement",
            "TASK-04",
            "Archive",
            "--text",
            "c",
            "--in",
            "spec/b.spec",
            "--dry-run",
        ],
    );
    let twice_format = sf(
        &project,
        &[
            "new",
            "--format",
            "json",
            "requirement",
            "TASK-04",
            "Archive",
            "--text",
            "c",
            "--in",
            "spec/project.spec",
            "--dry-run",
            "--format",
            "human",
        ],
    );
    for run in [&twice_in, &twice_format] {
        assert_eq!(run.code, 2, "{}{}", run.stdout, run.stderr);
        assert!(
            run.stderr.contains("cannot be used multiple times"),
            "{}",
            run.stderr
        );
    }
    assert_eq!(project.read(PROJECT), before);
    for absent in ["spec/a.spec", "spec/b.spec"] {
        assert!(!project.root().join(absent).exists(), "{absent}");
    }
}

#[specforge_test(requirement = "FEATURE-131")]
fn the_kinds_help_shows_each_option_as_declared() {
    let project = todo();
    let help = sf(&project, &["new", "requirement", "--help"]).exits(0);
    for text in [
        "--path <PATH>",
        "the nearest directory at or above it holding specforge.json",
        "[default: .]",
        "Output format: human or json",
        "[default: human]",
        "-h, --help",
        "created when missing",
    ] {
        assert!(help.stdout.contains(text), "{text}\n{}", help.stdout);
    }
}

#[specforge_test(requirement = "FEATURE-131")]
fn help_of_an_unknown_kind_is_refused_as_unknown_kind() {
    let project = todo();
    let run = sf(&project, &["new", "requirment", "--help"]);
    assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    assert!(run.stderr.contains("unknown_kind"), "{}", run.stderr);
    assert!(
        run.stderr.contains("did you mean 'requirement'?"),
        "{}",
        run.stderr
    );
    assert!(run.stdout.is_empty(), "{}", run.stdout);
}

#[specforge_test(requirement = "FEATURE-131")]
fn help_after_a_field_flag_is_the_kinds_help() {
    let project = todo();
    let before = project.read(PROJECT);
    let help = sf(
        &project,
        &[
            "new",
            "requirement",
            "TASK-04",
            "Archive",
            "--text",
            "c",
            "--help",
        ],
    )
    .exits(0);
    assert!(help.stdout.contains("--text <VALUE>"), "{}", help.stdout);
    assert_eq!(project.read(PROJECT), before);
}

#[specforge_test(requirement = "FEATURE-131")]
fn a_field_value_spelled_as_path_names_no_project() {
    let project = todo();
    let other = todo();
    let spelled = format!("--path={}", other.root().display());
    let run = sf(
        &project,
        &[
            "new",
            "requirement",
            "TASK-04",
            "Archive",
            "--text",
            &spelled,
            "--in",
            "spec/x.spec",
        ],
    );
    assert_eq!(run.code, 2, "{}{}", run.stdout, run.stderr);
    assert!(run.stderr.contains("--path"), "{}", run.stderr);
    for root in [other.root(), project.root()] {
        assert!(!root.join("spec/x.spec").exists(), "{root:?}");
    }
}

#[specforge_test(requirement = "FEATURE-131")]
fn core_edits_name_their_revision() {
    let project = todo();
    let before = project.read(PROJECT);
    let stale = format!("sha256:{}", "0".repeat(64));
    let run = sf(
        &project,
        &["set", "TASK-03", "--title", "List", "--revision", &stale],
    );
    assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    assert!(run.stderr.contains("[stale_revision]"), "{}", run.stderr);
    assert_eq!(project.read(PROJECT), before);
    // Without a revision, as today.
    sf(&project, &["set", "TASK-03", "--title", "List"]).exits(0);
}
