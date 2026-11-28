//! Plain tests a collector cannot link (`unlinked`) are linked by the host by their names before the merge: the part
//! before `__` is an entity, else the innermost module named after one, and the rest proves the obligation whose slug
//! it is. The collector is `@t/plain`, served in process, reading libtest's lines from its report.

use std::sync::Arc;

use serde_json::Value;
use specforge_effects::testing::MemoryConsent;
use specforge_extension_sdk::prelude::*;
use specforge_ops::analysis::collect::{self, Mode, Outcome, Request};
use specforge_ops::testing::{ScriptedMachine, caller};
use specforge_ops::view::ProjectView;
use specforge_project::SharedRuntime;
use specforge_project::testing::TestProject;
use specforge_test_macros::test as specforge_test;
use specforge_wasm::testing::InProcessRuntime;

const EXT: &str = "@t/plain";

/// `@t/plain` 1.0.0: a testable `behavior` and the collector `plain`, which reads each `test <path> ... ok|FAILED`
/// line of its report as an unlinked test.
fn declare() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
    c.kind("Behavior", |k| {
        k.keyword("behavior")
            .supports_verify(true)
            .verify_kinds(&["unit"]);
    });
    c.collector("plain", |k| {
        k.report("out/libtest.txt").collect(|input: &CollectInput| {
            let lines = input.reports.iter().flat_map(|r| r.content.lines());
            let unlinked = lines
                .filter_map(|line| line.strip_prefix("test "))
                .filter_map(|rest| rest.split_once(" ... "))
                .map(|(name, outcome)| CollectUnlinkedTest {
                    name: name.to_string(),
                    path: name.split("::").map(str::to_string).collect(),
                    status: if outcome == "ok" {
                        TestStatus::Passed
                    } else {
                        TestStatus::Failed
                    },
                })
                .collect();
            Ok(CollectOutput {
                unlinked,
                ..Default::default()
            })
        });
    });
    c
}

/// Collect the report `libtest` of a project holding behavior `login`, which owes "accepts valid credentials".
fn collected(libtest: &str) -> (TestProject, Outcome) {
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[EXT])
        .installing_enabled()
        .file(
            "a.spec",
            "behavior login \"Login\" {\n  verify unit \"accepts valid credentials\"\n}\n",
        )
        .file("out/libtest.txt", libtest);
    let runtime: SharedRuntime = Arc::new(InProcessRuntime::new().with(declare));
    let compiled = project.compile_in(runtime);
    let reports = [project.root().join("out/libtest.txt")];
    let outcome = collect::collect(
        &ProjectView::of(&compiled),
        Request {
            runner: Some("plain"),
            mode: Mode::Reports(&reports),
            announce: &mut |_, _| {},
            filter: None,
            caller: caller(),
        },
        &ScriptedMachine::new(),
        &MemoryConsent::default(),
    )
    .map_err(|refusal| format!("{}: {}", refusal.error.code, refusal.error.message))
    .unwrap();
    (project, outcome)
}

#[specforge_test(requirement = "FEATURE-128")]
fn collect_links_plain_tests_by_naming_convention() {
    let (project, outcome) = collected(
        "running 3 tests\n\
         test tests::login__accepts_valid_credentials ... ok\n\
         test login::rejects_a_locked_account ... FAILED\n\
         test tests::unrelated ... ok\n",
    );

    let runner = &outcome.runners[0];
    assert_eq!(
        (
            runner.stats.passed,
            runner.stats.failed,
            runner.by_convention
        ),
        (1, 1, 2),
        "{outcome:?}"
    );
    let raw = std::fs::read(project.root().join("specforge-report.json")).unwrap();
    let report: Value = serde_json::from_slice(&raw).unwrap();
    let tests = &report["results"]["login"]["tests"];
    // `__`: the rest is the obligation's slug, so the test proves it.
    assert_eq!(tests[0]["name"], "tests::login__accepts_valid_credentials");
    assert_eq!(tests[0]["verify"], "accepts valid credentials", "{report}");
    assert_eq!(tests[0]["status"], "passed");
    // The module names the entity; its test names none of its obligations. `tests::unrelated` names no entity.
    assert_eq!(tests[1]["name"], "login::rejects_a_locked_account");
    assert!(tests[1]["verify"].is_null(), "{report}");
    assert_eq!(tests[1]["status"], "failed");
    assert_eq!(tests.as_array().unwrap().len(), 2, "{report}");
}
