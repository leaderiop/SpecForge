//! The taskboard's SpecForge twin of its plan-time gates against what gsd-tools says (parity suite): `verify
//! command-paths`, `verify failure-directions`, `check gap-analysis plan-post` and `check decision-coverage plan`, each
//! field compared with the twin's answer or named with the reason it does not carry it. The goldens come from
//! `record.sh` (`gsd/parity/goldens/taskboard`, recorded on gsd-core 1.24.0). The gate-cutover twin proves the
//! blocking rows (`parity_plans`); the taskboard's plans are clean.

use std::path::Path;

use serde_json::{Value, json};

use super::accounted::accounted;
use super::parity_plans::{checked, entity_of};
use crate::harness::{Project, taskboard};

fn golden(name: &str) -> Value {
    let full = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parity/goldens/taskboard")
        .join(format!("{name}.json"));
    let text =
        std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("read {}: {e}", full.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name} is JSON: {e}"))
}

/// The value `specforge settings` resolves for a `@gsd/core` key.
pub(super) fn setting(p: &Project, key: &str) -> Value {
    let run = p.run(&["settings", "--extension", "@gsd/core", "--format", "json"]);
    assert_eq!(run.code, 0, "{}", run.all());
    let listed: Value = serde_json::from_str(&run.stdout).expect("settings prints JSON");
    listed["extensions"][0]["settings"]
        .as_array()
        .expect("settings")
        .iter()
        .find(|s| s["name"] == key)
        .unwrap_or_else(|| panic!("no setting {key}"))["value"]
        .clone()
}

/// The nodes `specforge query <name> --depth 1` prints.
fn neighbours(p: &Project, name: &str) -> Vec<Value> {
    let run = p.run(&["query", name, "--depth", "1", "--format", "json"]);
    assert_eq!(run.code, 0, "query {name}: {}", run.all());
    let graph: Value = serde_json::from_str(&run.stdout).expect("query prints JSON");
    graph["nodes"].as_array().expect("nodes").clone()
}

/// The diagnostics of `code` on the phase `id` or an entity it scopes.
fn on_phase<'a>(all: &'a [Value], code: &str, id: &str) -> Vec<&'a Value> {
    all.iter()
        .filter(|d| d["code"] == code)
        .filter(|d| {
            let on = entity_of(d);
            on == id || on.starts_with(&format!("{id}/"))
        })
        .collect()
}

/// The `automated` verify commands of the tasks of the phase `id`, in task order.
fn automated(p: &Project, id: &str) -> Vec<String> {
    let mut plans: Vec<String> = neighbours(p, id)
        .iter()
        .filter(|n| n["kind"] == "plan")
        .map(|n| n["id"].as_str().expect("an id").to_string())
        .collect();
    plans.sort();
    let mut commands = Vec::new();
    for plan in plans {
        let mut tasks: Vec<Value> = neighbours(p, &plan)
            .into_iter()
            .filter(|n| n["kind"] == "task")
            .collect();
        tasks.sort_by_key(|t| t["id"].as_str().unwrap_or_default().to_string());
        for task in tasks {
            for row in task["fields"]["verify"].as_array().into_iter().flatten() {
                commands.extend(row["automated"].as_str().map(String::from));
            }
        }
    }
    commands
}

const READ_ERROR: &str = "an unreadable PLAN.md; the twin's plans are entities the kernel compiled (ACCEPTANCE.md, CLI \
                          modules: the markdown readers are not applicable, `parity_roster/modules.rs` DOCUMENT)";

/// `verify command-paths` and `verify failure-directions`: the commands are the twin's `automated` verify rows (the
/// taskboard's tasks have only a bare `<verify>`, so both lists are empty), a blocker is `gsd/E320` and `gsd/E507`,
/// a command-path warning `gsd/W324`. A failing-direction warning is an `orphan` statement with no command, which the
/// twin cannot write: a verify row's `automated` is required (`src/kinds/plan.rs`, `VERIFY`), so it counts 0.
#[test]
fn taskboard_command_verdicts_match() {
    let p = taskboard();
    let all = checked(&p);
    for (name, blocker_code, warning_code, broken) in [
        (
            "verify-command-paths",
            "gsd/E320",
            Some("gsd/W324"),
            "broken",
        ),
        ("verify-failure-directions", "gsd/E507", None, "blocked"),
    ] {
        for phase in ["1", "2"] {
            let verdict = golden(&format!("{name}-{phase}"));
            accounted(
                &format!("{name}-{phase}"),
                &verdict,
                &["status", "commands", "counts"],
                &[("readError", READ_ERROR)],
            );
            accounted(
                &format!("{name}-{phase} counts"),
                &verdict["counts"],
                &["blocker", "warning", "total"],
                &[],
            );
            let id = format!("v1.0/0{phase}");
            let commands = automated(&p, &id);
            let listed: Vec<String> = verdict["commands"]
                .as_array()
                .expect("commands")
                .iter()
                .map(|c| c["command"].as_str().expect("a command").to_string())
                .collect();
            assert_eq!(listed, commands, "{name}-{phase} commands");
            let blocker = on_phase(&all, blocker_code, &id).len();
            let warning = warning_code.map_or(0, |code| on_phase(&all, code, &id).len());
            assert_eq!(
                verdict["counts"],
                json!({"blocker": blocker, "warning": warning, "total": commands.len()}),
                "{name}-{phase} counts"
            );
            assert_eq!(
                verdict["status"],
                if blocker > 0 { broken } else { "ok" },
                "{name}-{phase} status"
            );
        }
    }
}

/// `naturalKey`: digit runs padded to 8, so `REQ-2` sorts before `REQ-10`.
fn natural_key(item: &str) -> String {
    let mut key = String::new();
    let mut digits = String::new();
    for c in item.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            key.push_str(&format!("{digits:0>8}"));
            digits.clear();
        }
        key.push(c);
    }
    key.pop();
    key
}

/// `check gap-analysis plan-post`: the items are the phase's requirements and its context decisions, an item is open
/// when `gsd/W317` names it, and the table and summary are worded as the scope pass words W317's suggestion and
/// message (`src/passes/scope.rs`, `table` and `summary`); the gate runs when `workflow.post_planning_gaps` is on, and
/// it never blocks (W317 is a warning).
#[test]
fn taskboard_gap_analysis_matches() {
    let p = taskboard();
    let all = checked(&p);
    for phase in ["1", "2"] {
        let verdict = golden(&format!("gap-analysis-plan-post-{phase}"));
        let what = format!("gap-analysis-plan-post-{phase}");
        accounted(
            &what,
            &verdict,
            &[
                "block", "passed", "enabled", "table", "summary", "counts", "message",
            ],
            &[],
        );
        accounted(
            &format!("{what} counts"),
            &verdict["counts"],
            &["total", "covered", "uncovered"],
            &[],
        );
        let id = format!("v1.0/0{phase}");
        let nodes = neighbours(&p, &id);
        let phase_node = nodes
            .iter()
            .find(|n| n["id"] == id.as_str())
            .expect("the phase");
        let gaps = on_phase(&all, "gsd/W317", &id);
        let open: Vec<String> = gaps
            .iter()
            .filter_map(|d| {
                d["message"]
                    .as_str()?
                    .split_once(": ")
                    .map(|(_, ids)| ids.to_string())
            })
            .flat_map(|ids| ids.split(", ").map(String::from).collect::<Vec<_>>())
            .collect();
        let mut requirements: Vec<String> = phase_node["fields"]["requirements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_str().map(String::from))
            .collect();
        requirements.sort_by_key(|r| natural_key(r));
        let mut decisions: Vec<String> = nodes
            .iter()
            .filter(|n| n["kind"] == "decision" && n["fields"]["origin"] == "context")
            .map(|n| {
                let id = n["id"].as_str().expect("an id");
                id.rsplit('/').next().unwrap_or(id).to_string()
            })
            .collect();
        decisions.sort_by_key(|d| natural_key(d));
        let rows: Vec<(&str, String)> = requirements
            .into_iter()
            .map(|r| ("REQUIREMENTS.md", r))
            .chain(decisions.into_iter().map(|d| ("CONTEXT.md", d)))
            .collect();
        let uncovered = rows.iter().filter(|(_, item)| open.contains(item)).count();
        let summary = if uncovered == 0 {
            format!("✓ All {} items covered by plans", rows.len())
        } else {
            format!(
                "⚠ {uncovered} of {} items not covered by any plan",
                rows.len()
            )
        };
        let body: Vec<String> = rows
            .iter()
            .map(|(source, item)| {
                let status = if open.contains(item) {
                    "✗ Not covered"
                } else {
                    "✓ Covered"
                };
                format!("| {source} | {item} | {status} |")
            })
            .collect();
        let table = format!(
            "## Post-Planning Gap Analysis\n\n| Source | Item | Status |\n|--------|------|--------|\n{}\n\n{summary}\n",
            body.join("\n")
        );
        // The words are the twin's own: when W317 fires, its suggestion is this table (the kernel prints a line break
        // of a suggestion as `\n`) and its message starts with this summary.
        for gap in &gaps {
            assert_eq!(
                gap["suggestion"].as_str().map(|s| s.replace("\\n", "\n")),
                Some(table.clone()),
                "{what}: W317's table"
            );
            assert!(
                gap["message"]
                    .as_str()
                    .is_some_and(|m| m.starts_with(&summary)),
                "{what}: W317's summary"
            );
        }
        let twin = json!({
            "block": gaps.iter().any(|d| d["severity"] == "Error"),
            "passed": gaps.is_empty(),
            "enabled": setting(&p, "workflow.post_planning_gaps"),
            "table": table,
            "summary": summary,
            "counts": {"total": rows.len(), "covered": rows.len() - uncovered, "uncovered": uncovered},
            "message": table,
        });
        assert_eq!(twin, verdict, "{what}");
    }
}

/// `check decision-coverage plan` for phase 2: the trackable decisions are the context decisions of the phase, an
/// uncovered one is a `gsd/E310` on the phase, and the gate is `workflow.context_coverage_gate`.
#[test]
fn taskboard_decision_coverage_matches() {
    let p = taskboard();
    let all = checked(&p);
    let verdict = golden("decision-coverage-plan-2");
    accounted(
        "decision-coverage-plan-2",
        &verdict,
        &["passed", "skipped", "total", "covered", "uncovered"],
        &[(
            "message",
            "the sentence gsd-tools prints for its verdict; the twin's verdict is E310's absence, compared as `passed` \
             (ADR 0343 D3: the rest of a project's health is `specforge check`)",
        )],
    );
    let id = "v1.0/02";
    let total = neighbours(&p, id)
        .iter()
        .filter(|n| n["kind"] == "decision" && n["fields"]["origin"] == "context")
        .count();
    let uncovered: Vec<String> = on_phase(&all, "gsd/E310", id)
        .iter()
        .map(|d| {
            let decision = d["message"].as_str().unwrap_or_default().split('\'').nth(1);
            let decision = decision.unwrap_or_default();
            decision.rsplit('/').next().unwrap_or(decision).to_string()
        })
        .collect();
    let listed: Vec<String> = verdict["uncovered"]
        .as_array()
        .expect("uncovered")
        .iter()
        .map(|d| d["id"].as_str().expect("an id").to_string())
        .collect();
    assert_eq!(listed, uncovered, "uncovered");
    let gate = setting(&p, "workflow.context_coverage_gate") == true;
    assert_eq!(verdict["skipped"], !gate || total == 0, "skipped");
    assert_eq!(verdict["passed"], uncovered.is_empty(), "passed");
    assert_eq!(verdict["total"], total, "total");
    assert_eq!(verdict["covered"], total - uncovered.len(), "covered");
}
