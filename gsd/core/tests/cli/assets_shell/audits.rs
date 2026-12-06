//! The audits' and the verifiers' blocks read what their commands answer: audit-uat's milestone and counts, and the
//! prisma migration check's exit.

use super::{Shell, asset, fence_after, line};
use crate::harness::{Project, project, taskboard};

const AUDIT_UAT: &str = "gsd-core/workflows/audit-uat.md";

/// audit-uat's initialize block, run as written (no `MILESTONE` in the environment): `[milestone|scanned|open]`.
fn audit(sh: &Shell, p: &Project) -> (String, String, i32) {
    let fence = fence_after(&asset(AUDIT_UAT), "<step name=\"initialize\">");
    sh.run_in(
        p.root(),
        &format!("{fence}\nprintf '[%s|%s|%s]' \"$MILESTONE\" \"$FILES_SCANNED\" \"$OPEN_ITEMS\""),
    )
}

/// audit-uat binds the milestone it audits from the graph and counts the open items from fields the query answers: the
/// taskboard's phase 01 holds a UAT session and a verification, and its test U2 is an `issue`; once U2 passes nothing
/// is open. The roadmap twin holds no session and no verification. The text reads none of upstream's `summary` fields.
#[test]
fn audit_uat_audits_the_current_milestone_with_and_without_open_items() {
    let sh = Shell::without_jq();
    let p = taskboard();
    let (out, err, code) = audit(&sh, &p);
    assert_eq!((out.as_str(), code), ("[v1.0|2|1]", 0), "{err}");
    p.edit("spec/verify.spec", "  result   issue", "  result   pass");
    let (out, err, code) = audit(&sh, &p);
    assert_eq!((out.as_str(), code), ("[v1.0|2|0]", 0), "{err}");
    let (out, err, code) = audit(&sh, &project("roadmap"));
    assert_eq!(code, 0, "{out} {err}");
    assert!(out.ends_with("|0|0]"), "{out} {err}");
    let text = asset(AUDIT_UAT);
    for upstream in ["If `summary.", "parse_gap", "`results` array"] {
        assert!(!text.contains(upstream), "audit-uat still reads {upstream}");
    }
}

/// The prisma migration check answers the run as JSON: a missing npx is `.exit` 127 in the answer, where `--pick
/// .stdout` printed nothing and passed the check.
#[test]
fn the_prisma_check_shows_a_missing_npx() {
    let sh = Shell::only(&[]);
    let text = asset("gsd-core/references/verification-patterns.md");
    let check = line(&text, "MIG=$(specforge run");
    let p = project("empty");
    let (out, err, code) = sh.run_in(p.root(), &format!("{check}\nprintf '%s' \"$MIG\""));
    assert_eq!(code, 0, "{out} {err}");
    let answer: serde_json::Value =
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out:?} {err}"));
    assert_eq!(answer["exit"], 127, "{answer}");
    assert!(
        !text.contains("--pick .stdout -- npx prisma migrate status"),
        "the check reads stdout alone"
    );
}

/// The nyquist auditor runs a gap's own tests: its jest and vitest rows narrow the collector's run with `--filter`
/// (the runner's `-t` name pattern), in the full agent and its compact variant alike.
#[test]
fn the_nyquist_auditor_runs_only_the_gaps_tests() {
    for path in [
        "agents/gsd-nyquist-auditor.md",
        "agents/gsd-nyquist-auditor.compact.md",
    ] {
        let text = asset(path);
        for runner in ["jest", "vitest"] {
            let row = line(&text, &format!("| {runner} |"));
            assert!(
                row.contains(&format!(
                    "--runner javascript-{runner} --filter \"{{test name}}\" --yes"
                )),
                "{path}: {row}"
            );
        }
    }
}
