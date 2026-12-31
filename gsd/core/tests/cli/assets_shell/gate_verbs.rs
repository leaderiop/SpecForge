//! A capability gate's verdict comes from the gate's own verb, never from `specforge check`: the execute:pre and
//! plan:pre steps run `specforge gsd <verb> <phase>`, whose answer holds `block`, with `@gsd/security` as the gate
//! capability.

use super::{Shell, asset, fence_after};
use crate::harness::{Project, taskboard};

const STEPS: [&str; 2] = [
    "gsd-core/workflows/execute-phase/steps/pre-execute-gate-hooks.md",
    "gsd-core/workflows/plan-phase/steps/plan-pre-dispatch.md",
];

/// The predicate arm of `step` with the gate verb `verb`, run for phase 01: `(CHECK_EXIT, GATE_RESULT)`.
fn gate(sh: &Shell, p: &Project, step: &str, verb: &str) -> (String, serde_json::Value) {
    let fence = fence_after(&asset(step), "When `check.predicate` is set");
    let at = fence.find("GATE_VERB=").expect("the arm names its verb");
    let end = at + fence[at..].find('\n').expect("the verb's line ends");
    let fence = format!("{}GATE_VERB='{verb}'{}", &fence[..at], &fence[end..]);
    let (out, err, code) = sh.run_in(
        p.root(),
        &format!("PHASE_ID=v1.0/01\n{fence}\nprintf '%s\\n%s' \"$CHECK_EXIT\" \"$GATE_RESULT\""),
    );
    assert_eq!(code, 0, "{step}: {out} {err}");
    let (exit, result) = out.split_once('\n').unwrap_or((&out, ""));
    let result = serde_json::from_str(result).unwrap_or(serde_json::Value::Null);
    (exit.to_string(), result)
}

/// A blocking gate blocks and a passing one passes: `security-gate` blocks phase 01, which has no security audit,
/// while enforcement is on, and passes it once enforcement is off. A verb no extension declares is a check-command
/// failure (a non-zero exit, routed by `onError`), never a verdict.
#[test]
fn a_gate_step_reads_the_gates_own_verdict() {
    let sh = Shell::only(&[]);
    let p = taskboard().with_extension("@gsd/security", "GSD_SECURITY_WASM");
    for step in STEPS {
        let (exit, result) = gate(&sh, &p, step, "security-gate");
        assert_eq!(
            (exit.as_str(), &result["block"]),
            ("0", &true.into()),
            "{step}: {result}"
        );
        let (exit, _) = gate(&sh, &p, step, "nothing-gate");
        assert_ne!(exit, "0", "{step}: an undeclared verb is a failed check");
    }
    let run = p.run(&[
        "settings",
        "set",
        "@gsd/security",
        "workflow.security_enforcement",
        "false",
    ]);
    assert_eq!(run.code, 0, "{}", run.all());
    for step in STEPS {
        let (exit, result) = gate(&sh, &p, step, "security-gate");
        assert_eq!(
            (exit.as_str(), &result["block"]),
            ("0", &false.into()),
            "{step}: {result}"
        );
    }
}

/// No capability gate's verdict is read from `specforge check`, whose answer is a list of diagnostics with no `block`.
#[test]
fn no_gate_arm_reads_specforge_check() {
    for path in [
        STEPS[0],
        STEPS[1],
        "gsd-core/workflows/execute-phase/steps/wave-post-gate-hooks.md",
        "gsd-core/workflows/execute-phase/steps/verify-phase-goal.md",
        "gsd-core/workflows/plan-phase.md",
        "gsd-core/workflows/verify-work.md",
        "gsd-core/workflows/ship.md",
    ] {
        let text = asset(path);
        assert!(
            !text.contains("GATE_RESULT=$(specforge check --format json) &&"),
            "{path} reads a gate's verdict from specforge check"
        );
    }
}
