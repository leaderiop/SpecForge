//! Cross-process determinism gate (hardening-plan D1, S1; R-6).
//!
//! HashMap iteration order is seeded per process, so in-process repetition
//! cannot prove run-to-run determinism. This test spawns the real binary
//! 20 times over a fixture whose diagnostics depend on cycle detection (a
//! phase dependency cycle with a feeder phase) and asserts byte-identical
//! stdout, stderr, and exit code on every run.
//!
//! It also pins the D1 semantics: only nodes ON the cycle are flagged — a
//! feeder node leading into the cycle is not.

use crate::support::{Cli, TestProject};
use specforge_ops::testing::specs;

/// phase 01 ⇄ 02 (a real 2-cycle), with phase 03 feeding into it. A cycle
/// member is reported by the host (W061) and by `@gsd/core` (gsd/E102).
fn setup_cycle_project() -> TestProject {
    let spec = "\
milestone v1 \"First release\" {
}

phase 01 \"Cycle A\" {
    milestone        v1
    slug             \"cycle-a\"
    goal             \"On the cycle\"
    depends_on       [02]
    success_criteria [\"It closes\", \"It is checked\"]
}

phase 02 \"Cycle B\" {
    milestone        v1
    slug             \"cycle-b\"
    goal             \"On the cycle\"
    depends_on       [01]
    success_criteria [\"It closes\", \"It is checked\"]
}

phase 03 \"Feeder\" {
    milestone        v1
    slug             \"feeder\"
    goal             \"Leads into the cycle\"
    depends_on       [02]
    success_criteria [\"It closes\", \"It is checked\"]
}
";
    TestProject::new()
        .config(|c| c["name"] = "det-fixture".into())
        .enabling(&specs::GSD)
        .file("cycle.spec", spec)
}

fn run_check(dir: &TestProject) -> (Vec<u8>, Vec<u8>, i32) {
    let out = Cli::on(dir).run(&["check"]);
    (out.stdout.into_bytes(), out.stderr.into_bytes(), out.code)
}

#[test]
fn check_output_identical_across_20_processes() {
    let dir = setup_cycle_project();

    let mut first: Option<(Vec<u8>, Vec<u8>, i32)> = None;
    for run in 0..20 {
        let result = run_check(&dir);
        match &first {
            None => first = Some(result),
            Some(expected) => {
                assert_eq!(
                    &result, expected,
                    "run {run}: check output differs from run 0 (nondeterminism)"
                );
            }
        }
    }
}

#[test]
fn cycle_members_flagged_feeder_not_flagged() {
    let dir = setup_cycle_project();
    let (_stdout, stderr, _code) = run_check(&dir);
    // Diagnostics render to stderr; stdout carries nothing for `check`.
    let text = String::from_utf8_lossy(&stderr);

    let on_cycle: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("gsd/E102") && l.contains("is on a dependency cycle"))
        .collect();
    let cycle: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("W061") && l.contains("cycle detected"))
        .collect();

    // The members are flagged, each once, and the host's cycle names them.
    assert_eq!(on_cycle.len(), 2, "output:\n{text}");
    assert!(
        on_cycle[0].contains("'v1/01'") && on_cycle[1].contains("'v1/02'"),
        "cycle members must be flagged; output:\n{text}"
    );
    assert_eq!(
        cycle,
        ["[W061] Warning: reference cycle detected: v1/01 -> v1/02 -> v1/01"]
    );
    // The feeder leads into the cycle but is not part of it (D1 semantics).
    assert!(
        !on_cycle.iter().chain(&cycle).any(|l| l.contains("v1/03")),
        "feeder node v1/03 must not be flagged as a cycle member; output:\n{text}"
    );
}
