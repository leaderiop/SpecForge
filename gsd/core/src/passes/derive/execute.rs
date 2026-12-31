//! The computed values of execution: a plan's status, whether it is quick, whether a summary names it and the files
//! it touched, a task's status, a summary's duration, actuals and key files, and a deliverable check's status.
//!
//! Plan status follows GSD's executor (`spec/plan.md`): `complete` or `halted` from its summary; `blocked` when a halted
//! plan it depends on (at any depth, in its own phase) or a dependency cycle stops it (`halt`); `executing` when a
//! recorded commit names it and it has no summary. Before any of that the plan-check verdicts decide (`plan_check`):
//! `checked` while the four plan-check rules (gsd/W311, W313, W315, W316) each hold a fresh passing verdict, `draft`
//! otherwise, and `ready` when none is judged (`workflow.plan_check` is off: GSD's no-check path). A value is absent
//! where its inputs are: a summary with only `started` has no `duration`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use specforge_extension_sdk::prelude::*;

use super::halt::{self, Node};
use crate::passes::commits::Commit;
use crate::passes::plans::{of_kind, rows, tasks_by_plan, text};
use crate::passes::thread::{Evidence, Thread};
use crate::scope::scope_of;
use crate::time::seconds;

pub fn value(entity: &str, field: &str, value: impl Into<Value>) -> PassValue {
    PassValue {
        entity: entity.to_string(),
        field: field.to_string(),
        value: value.into(),
    }
}

/// The summary of each plan, by plan id: the first by id when a plan has several (GSD has one file per plan).
pub fn summaries(input: &PassInput) -> BTreeMap<&str, &PassEntity> {
    let mut found: BTreeMap<&str, &PassEntity> = BTreeMap::new();
    let mut all: Vec<&PassEntity> = of_kind(input, "summary").collect();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    for summary in all {
        found.entry(scope_of(&summary.id)).or_insert(summary);
    }
    found
}

/// A summary's `status`, case-folded: GSD reads it that way (`plan-dependency-graph.cts:47-60`).
pub(super) fn status_of(summary: &PassEntity) -> String {
    text(summary, "status").unwrap_or_default().to_lowercase()
}

/// The rules that check a plan.
const PLAN_CHECK: [&str; 4] = ["gsd/W311", "gsd/W313", "gsd/W315", "gsd/W316"];

/// A plan before execution: `checked` while all four plan-check verdicts are fresh and passing, `draft` while any is
/// missing, stale, unrecorded or failing, `ready` when the rules judge it not at all (a gated rule has no
/// judgement, and a pass is sent no settings, so the absence of all four is the signal).
fn plan_check(plan: &PassEntity) -> &'static str {
    let judged: Vec<_> = plan
        .judgements
        .iter()
        .filter(|j| PLAN_CHECK.contains(&j.rule.as_str()))
        .collect();
    if judged.is_empty() {
        "ready"
    } else if judged.len() == PLAN_CHECK.len()
        && judged.iter().all(|j| j.passed && j.state == "fresh")
    {
        "checked"
    } else {
        "draft"
    }
}

/// The status of every plan, by plan id.
pub fn plan_statuses<'a>(
    input: &'a PassInput,
    commits: &[Commit],
) -> BTreeMap<&'a str, &'static str> {
    let summaries = summaries(input);
    let mut phases: BTreeMap<&str, Vec<&PassEntity>> = BTreeMap::new();
    for plan in of_kind(input, "plan") {
        phases.entry(scope_of(&plan.id)).or_default().push(plan);
    }
    let mut blocked: BTreeSet<&str> = BTreeSet::new();
    for plans in phases.values() {
        let in_phase: BTreeSet<&str> = plans.iter().map(|p| p.id.as_str()).collect();
        let nodes: Vec<Node> = plans
            .iter()
            .map(|plan| Node {
                id: &plan.id,
                depends_on: input
                    .edges
                    .iter()
                    .filter(|e| e.label == "depends_on" && e.source == plan.id)
                    .map(|e| e.target.as_str())
                    .filter(|t| in_phase.contains(t))
                    .collect(),
                halted: summaries
                    .get(plan.id.as_str())
                    .is_some_and(|s| status_of(s) == "halted"),
            })
            .collect();
        blocked.extend(halt::blocked(&nodes));
    }
    let named: BTreeSet<&str> = commits.iter().filter_map(|c| c.plan.as_deref()).collect();
    of_kind(input, "plan")
        .map(|plan| {
            let id = plan.id.as_str();
            let status = match summaries.get(id).map(|s| status_of(s)).as_deref() {
                Some("halted") => "halted",
                Some("complete") => "complete",
                _ if blocked.contains(id) => "blocked",
                _ if named.contains(id) => "executing",
                _ => plan_check(plan),
            };
            (id, status)
        })
        .collect()
}

/// The paths a plan's commits created, and those they only modified, sorted.
fn key_files(commits: &[&Commit]) -> (Vec<String>, Vec<String>) {
    let created: BTreeSet<&String> = commits.iter().flat_map(|c| &c.created).collect();
    let touched: BTreeSet<&String> = commits.iter().flat_map(|c| &c.files).collect();
    (
        created.iter().map(|p| (*p).clone()).collect(),
        touched.difference(&created).map(|p| (*p).clone()).collect(),
    )
}

/// `completed` − `started` as GSD writes it: `"{N} min"` under an hour, `"{H}h {M}m"` from there on.
fn duration(summary: &PassEntity) -> Option<String> {
    let started = seconds(text(summary, "started")?)?;
    let completed = seconds(text(summary, "completed")?)?;
    let minutes = completed.checked_sub(started).filter(|s| *s >= 0)? / 60;
    Some(if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{}h {}m", minutes / 60, minutes % 60)
    })
}

/// A check's status from the test facts: `fail` when a test fact its `ref` names failed, `pass` when one passed,
/// `unknown` when none did. No test fact, no status.
fn check_statuses(input: &PassInput, deliverable: &PassEntity) -> Vec<PassValue> {
    let thread = Thread::of(input);
    if !thread.ran() {
        return Vec::new();
    }
    rows(deliverable, "checks")
        .iter()
        .enumerate()
        .filter_map(|(i, check)| {
            let reference = check.get("ref")?;
            let status = match thread.evidence(thread.named(reference)) {
                Evidence::Failed => "fail",
                Evidence::Passed => "pass",
                Evidence::NotRun | Evidence::NoTest => "unknown",
            };
            Some(value(
                &deliverable.id,
                &format!("checks[{i}].status"),
                status,
            ))
        })
        .collect()
}

/// A task is done when a recorded commit names it or its plan is `complete`; `pending` otherwise: a task's `status`.
fn task_done(
    task: &PassEntity,
    commits: &[Commit],
    statuses: &BTreeMap<&str, &'static str>,
) -> bool {
    commits
        .iter()
        .any(|c| c.task.as_deref() == Some(task.id.as_str()))
        || statuses.get(scope_of(&task.id)) == Some(&"complete")
}

pub fn values(
    input: &PassInput,
    commits: &[Commit],
    statuses: &BTreeMap<&str, &'static str>,
) -> Vec<PassValue> {
    let mut out: Vec<PassValue> = statuses
        .iter()
        .map(|(plan, status)| value(plan, "status", *status))
        .collect();
    let summarized = summaries(input);
    for plan in of_kind(input, "plan") {
        out.push(value(&plan.id, "quick", !plan.fields.contains_key("phase")));
        out.push(value(
            &plan.id,
            "summarized",
            summarized.contains_key(plan.id.as_str()),
        ));
        let touched: BTreeSet<&String> = commits
            .iter()
            .filter(|c| c.plan.as_deref() == Some(plan.id.as_str()))
            .flat_map(|c| c.files.iter().chain(&c.created))
            .collect();
        if !touched.is_empty() {
            let touched: Vec<&String> = touched.into_iter().collect();
            out.push(value(&plan.id, "files_touched", json!(touched)));
        }
    }
    for task in of_kind(input, "task") {
        let done = task_done(task, commits, statuses);
        out.push(value(
            &task.id,
            "status",
            if done { "done" } else { "pending" },
        ));
    }
    let tasks = tasks_by_plan(input);
    for summary in of_kind(input, "summary") {
        let plan = scope_of(&summary.id);
        let of_plan: Vec<&Commit> = commits
            .iter()
            .filter(|c| c.plan.as_deref() == Some(plan))
            .collect();
        if let Some(duration) = duration(summary) {
            out.push(value(&summary.id, "duration", duration));
        }
        out.push(value(
            &summary.id,
            "actuals",
            json!({ "tasks": tasks.get(plan).map_or(0, Vec::len), "commits": of_plan.len() }),
        ));
        let (created, modified) = key_files(&of_plan);
        if !created.is_empty() {
            out.push(value(&summary.id, "files_created", created));
        }
        if !modified.is_empty() {
            out.push(value(&summary.id, "files_modified", modified));
        }
    }
    for deliverable in of_kind(input, "deliverable") {
        out.extend(check_statuses(input, deliverable));
    }
    out
}

#[cfg(test)]
mod tests;
