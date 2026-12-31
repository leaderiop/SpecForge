//! execute-phase's per-plan dispatch blocks, as `specforge gsd reference` serves them: the executor a plan's
//! `agent_hint` routes to, the TDD gate split and the `--gaps-only` selection.

use super::{Shell, fence_after};
use crate::harness::{Project, project};
use gsd_core::agents::roster::AGENTS;

const ROUTING: &str = "gsd-core/workflows/execute-phase/steps/per-plan-executor-routing.md";
const SPLIT: &str = "gsd-core/workflows/execute-phase/steps/tdd-gate-split-dispatch.md";
const PLAN: &str = "v1.0/01/01-01";

/// The reference `path` as `specforge gsd reference` serves it, its settings filled.
fn served(p: &Project, path: &str) -> String {
    let run = p.run(&["gsd", "reference", path]);
    assert_eq!(run.code, 0, "{path}: {}", run.all());
    run.stdout
}

/// The execute fixture with plan 01-01's `agent_hint` set to `hint`, when one is given.
fn with_hint(hint: Option<&str>) -> Project {
    let p = project("execute");
    if let Some(hint) = hint {
        p.edit(
            "spec/plans.spec",
            "  type           execute\n",
            &format!("  type           execute\n  agent_hint     \"{hint}\"\n"),
        );
    }
    p
}

/// The routing block for plan 01-01 with `home` as `HOME`: `(EXECUTOR_TYPE, stderr)`.
fn route(sh: &Shell, p: &Project, home: &std::path::Path) -> (String, String) {
    let fence = fence_after(&served(p, ROUTING), "## Resolution");
    let (out, err, code) = sh.run_in(
        p.root(),
        &format!("HOME='{}'\nplan_id={PLAN}\n{fence}", home.display()),
    );
    assert_eq!(code, 0, "{out} {err}");
    let executor = out
        .lines()
        .find_map(|l| l.strip_prefix("EXECUTOR_TYPE="))
        .unwrap_or_else(|| panic!("no EXECUTOR_TYPE: {out} {err}"));
    (executor.to_string(), err)
}

/// A plan's `agent_hint` routes it to an executor installed on the runtime, in the project's agent directory or the
/// user's; the setting `workflow.agent_hint_routing` off, a GSD role, a name that is no agent's or an agent not
/// installed all leave it on gsd-executor.
#[test]
fn an_agent_hint_routes_to_an_installed_executor() {
    let sh = Shell::only(&[]);
    let home = tempfile::tempdir().expect("a home");
    let p = with_hint(None);
    assert_eq!(route(&sh, &p, home.path()).0, "gsd-executor");

    let p = with_hint(Some("my-exec"));
    let (executor, err) = route(&sh, &p, home.path());
    assert_eq!(executor, "gsd-executor", "not installed");
    assert!(err.contains("not installed"), "{err}");
    p.write(".claude/agents/my-exec.md", "---\nname: my-exec\n---\n");
    assert_eq!(route(&sh, &p, home.path()).0, "my-exec");
    p.settings(serde_json::json!({"workflow.agent_hint_routing": false}));
    assert_eq!(route(&sh, &p, home.path()).0, "gsd-executor", "routing off");

    let p = with_hint(Some("user-exec"));
    std::fs::create_dir_all(home.path().join(".claude/agents")).expect("agents/");
    std::fs::write(home.path().join(".claude/agents/user-exec.md"), "x").expect("an agent");
    assert_eq!(
        route(&sh, &p, home.path()).0,
        "user-exec",
        "the user's agent"
    );

    for hint in ["gsd-verifier", "../my-exec", "a b"] {
        let p = with_hint(Some(hint));
        p.write(".claude/agents/gsd-verifier.md", "x");
        let (executor, err) = route(&sh, &p, home.path());
        assert_eq!(executor, "gsd-executor", "{hint}");
        assert!(err.contains("warning"), "{hint}: {err}");
    }
}

/// The routing block refuses every GSD role but the executor: its list is the roster's.
#[test]
fn the_routing_block_refuses_every_gsd_role() {
    let text = served(&project("execute"), ROUTING);
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("gsd-advisor-researcher|"))
        .expect("the roles' case");
    let roles: Vec<&str> = AGENTS
        .iter()
        .map(|a| a.id)
        .filter(|id| *id != "gsd-executor")
        .collect();
    assert_eq!(line.trim(), format!("{})", roles.join("|")));
}

/// The TDD gate split fires: `@gsd/core` declares the gate keys `model_overrides.<agent>.tdd-red` and
/// `.tdd-green-refactor`, `settings set` takes them, and a RED model other than the executor's splits a `tdd` plan.
#[test]
fn a_tdd_plan_with_two_gate_models_splits() {
    let sh = Shell::only(&[]);
    let p = project("execute");
    p.edit(
        "spec/plans.spec",
        "  type           execute\n",
        "  type           tdd\n",
    );
    for (key, model) in [
        ("model_overrides.gsd-executor.tdd-red", "heavy"),
        (
            "model_overrides.gsd-executor.tdd-green-refactor",
            "standard",
        ),
    ] {
        let run = p.run(&["settings", "set", "@gsd/core", key, model]);
        assert_eq!(run.code, 0, "{key}: {}", run.all());
    }
    let refused = p.run(&[
        "settings",
        "set",
        "@gsd/core",
        "model_overrides.gsd-executor.tdd-blue",
        "x",
    ]);
    assert_ne!(refused.code, 0, "{}", refused.all());
    let part1 = |p: &Project| {
        let fence = fence_after(&served(p, SPLIT), "## Part 1");
        let (out, err, code) = sh.run_in(
            p.root(),
            &format!("TDD_MODE=true\nEXECUTOR_TYPE=gsd-executor\nplan_id={PLAN}\n{fence}"),
        );
        assert_eq!(code, 0, "{out} {err}");
        out
    };
    assert_eq!(
        part1(&p),
        "TDD_GATE_SPLIT=true\nTDD_RED_MODEL=heavy\nTDD_GREEN_MODEL=standard\n"
    );
    let run = p.run(&[
        "settings",
        "set",
        "@gsd/core",
        "model_overrides.gsd-executor.tdd-red",
        "standard",
    ]);
    assert_eq!(run.code, 0, "{}", run.all());
    assert!(part1(&p).starts_with("TDD_GATE_SPLIT=false\n"), "one model");
}

/// `--gaps-only` selects the plans that close a gap and leaves the others; only a phase with no gap plan is refused.
#[test]
fn gaps_only_selects_the_gap_plans() {
    let sh = Shell::only(&[]);
    let gaps = |p: &Project| {
        let fence = fence_after(
            &super::asset("gsd-core/workflows/execute-phase.md"),
            "**Gap selection",
        );
        sh.run_in(
            p.root(),
            &format!("GAPS_ONLY=true\nPHASE_ID=v1.0/01\n{fence}"),
        )
    };
    let p = project("verify");
    let (out, err, code) = gaps(&p);
    assert_ne!(code, 0, "{out}");
    assert!(err.contains("no gap-closure plan"), "{err}");
    p.edit(
        "spec/plans.spec",
        "  depends_on     [01-01]\n  files_modified [\"src/complete.js\"]\n",
        "  depends_on     [01-01]\n  gap_closure    [v1.0/01/01-VERIFICATION/VG1]\n  files_modified [\"src/complete.js\"]\n",
    );
    let (out, err, code) = gaps(&p);
    assert_eq!((out.as_str(), code), ("v1.0/01/01-02\n", 0), "{err}");
}
