//! `phase` (D-r41-8): the roadmap's phase CRUD behind `/gsd-phase`. The action is chosen by flag, as upstream's
//! `[--insert X|--remove N|--edit N]`: none adds, `--insert` makes a decimal phase, `--remove` deletes a phase and
//! renumbers the later ones in one plan, `--edit` sets fields (a new name retitles the phase and rewrites its slug),
//! `--promote` moves a backlog phase (999.x) into the numbered phases, and `--backlog` adds a phase to the backlog at
//! the first free 999.x number.
//!
//! Also ports gsd-core bin/lib modules: phase-estimation.cjs, phase-id-card.cjs, phase-id-display.cjs, phase-
//! id.cjs, phase-lifecycle.cjs, phase-locator.cjs, phase-status.cjs.
//!
//! gsd-core modules this file ports: phase-id.cjs, phase.cjs.

mod promote;
mod remove;

use std::cmp::Ordering;

use serde_json::{Value, json};
use specforge_extension_sdk::prelude::*;

use super::support::{self, answer, fields, given, required, run, text, texts};
use crate::branch::slug;

const TO_BE_PLANNED: &str = "[To be planned]";
const URGENT: &str = "[Urgent work - to be planned]";

/// A phase name: `05`, `05.1` or `999.1`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Number {
    pub whole: u32,
    pub decimal: Option<u32>,
    /// The digits `whole` was written with: `05` stays two wide.
    pub width: usize,
}

impl Number {
    pub fn parse(name: &str) -> Option<Number> {
        let (whole, decimal) = match name.split_once('.') {
            Some((w, d)) => (w, Some(d.parse().ok()?)),
            None => (name, None),
        };
        Some(Number {
            whole: whole.parse().ok()?,
            decimal,
            width: whole.len(),
        })
    }

    pub fn backlog(self) -> bool {
        self.whole == 999
    }

    pub fn name(self) -> String {
        let whole = format!("{:0width$}", self.whole, width = self.width);
        match self.decimal {
            Some(d) => format!("{whole}.{d}"),
            None => whole,
        }
    }
}

impl PartialOrd for Number {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Number {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.whole, self.decimal).cmp(&(other.whole, other.decimal))
    }
}

/// A phase of the milestone being edited.
pub(super) struct Phase<'a> {
    pub node: &'a GraphNode,
    pub number: Number,
}

/// The milestone named by `--milestone`, else the only one that is neither closed nor abandoned.
fn milestone<'a>(call: &CommandCall<'a>) -> Result<&'a GraphNode, String> {
    if let Some(name) = text(call, "milestone")? {
        return super::support::node(call, "milestone", name);
    }
    let open: Vec<&GraphNode> = call
        .graph()
        .nodes()
        .iter()
        .filter(|n| {
            n.kind == "milestone" && !n.has_field("completion") && !n.has_field("abandoned")
        })
        .collect();
    match open.as_slice() {
        [one] => Ok(one),
        [] => Err("the project has no open milestone: name the milestone with --milestone".into()),
        many => Err(format!(
            "name the milestone with --milestone: {}",
            many.iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// The milestone's phases, in order.
pub(super) fn phases<'a>(call: &CommandCall<'a>, milestone: &GraphNode) -> Vec<Phase<'a>> {
    let mut found: Vec<Phase<'a>> = call
        .graph()
        .nodes()
        .iter()
        .filter(|n| {
            n.kind == "phase"
                && support::target(call.graph(), &n.id, "milestone") == Some(&milestone.id)
        })
        .filter_map(|node| {
            let name = node.id.rsplit('/').next()?;
            Some(Phase {
                node,
                number: Number::parse(name)?,
            })
        })
        .collect();
    found.sort_by_key(|p| p.number);
    found
}

/// The phase `name` names (`05`, `05.1`, `999.1`) among `phases`, the phases of `ms`. A phase another milestone holds
/// is named with that milestone and `ms` (upstream #5893), not reported as missing.
pub(super) fn find<'a, 'p>(
    call: &CommandCall<'a>,
    ms: &GraphNode,
    phases: &'p [Phase<'a>],
    name: &str,
) -> Result<&'p Phase<'a>, String> {
    let number = Number::parse(name).ok_or_else(|| format!("'{name}' is not a phase number"))?;
    if let Some(phase) = phases.iter().find(|p| p.number == number) {
        return Ok(phase);
    }
    Err(match holders(call, ms, &number).as_slice() {
        [] => format!("no phase '{name}' in this milestone"),
        many => format!(
            "phase '{name}' is in milestone {}, but this edits milestone {}: --milestone names the milestone to edit",
            many.join(", "),
            ms.id
        ),
    })
}

/// The milestones other than `ms` that hold a phase numbered `number`.
fn holders<'g>(call: &CommandCall<'g>, ms: &GraphNode, number: &Number) -> Vec<&'g str> {
    let mut holders: Vec<&str> = call
        .graph()
        .nodes()
        .iter()
        .filter(|n| {
            n.kind == "phase"
                && n.id
                    .rsplit('/')
                    .next()
                    .and_then(Number::parse)
                    .is_some_and(|n| n == *number)
        })
        .filter_map(|n| support::target(call.graph(), &n.id, "milestone"))
        .filter(|m| *m != ms.id)
        .collect();
    holders.sort_unstable();
    holders.dedup();
    holders
}

/// The phase a `--depends-on` item `name` names, by its id: one of `ms`'s own, since another `--milestone` would edit
/// another phase.
fn dependency(
    call: &CommandCall<'_>,
    ms: &GraphNode,
    phases: &[Phase<'_>],
    name: &str,
) -> Result<String, String> {
    let elsewhere = Number::parse(name)
        .filter(|n| !phases.iter().any(|p| p.number == *n))
        .map(|n| holders(call, ms, &n))
        .unwrap_or_default();
    if !elsewhere.is_empty() {
        return Err(format!(
            "a phase may depend only on phases of its own milestone (phase '{name}' is in milestone {})",
            elsewhere.join(", ")
        ));
    }
    target(call, ms, phases, name).map(|p| p.node.id.clone())
}

/// The phase `name` names; a backlog phase is only a target of `--remove` and `--promote`.
pub(super) fn target<'a, 'p>(
    call: &CommandCall<'a>,
    ms: &GraphNode,
    phases: &'p [Phase<'a>],
    name: &str,
) -> Result<&'p Phase<'a>, String> {
    if Number::parse(name).is_some_and(Number::backlog) {
        return Err(format!(
            "phase '{name}' is a backlog phase: only --remove and --promote act on 999.x"
        ));
    }
    find(call, ms, phases, name)
}

/// What a phase's name sets, for `--add` and `--edit` alike: its title, the name a person calls it by (ADR 0387), and
/// the slug derived from it, which names the phase's branch (`git.phase_branch_template`'s `{slug}`).
struct Named {
    title: String,
    slug: Value,
}

/// Refused, on `--add` as on `--edit`: a name of more than one line (a carriage return as a line feed), and one with no
/// ASCII letter or digit, whose slug, the phase's directory and branch word, would be empty.
fn named(name: &str) -> Result<Named, String> {
    let name = name.trim();
    if name.contains(['\n', '\r']) {
        return Err("a phase's name is one line: it is the phase's title".into());
    }
    let slug = slug(name);
    if slug.is_empty() {
        return Err(format!(
            "a phase's name holds an ASCII letter or digit: '{name}' gives no slug, the word that names the phase's \
             directory and branch"
        ));
    }
    Ok(Named {
        title: name.to_string(),
        slug: json!(slug),
    })
}

/// Creates the phase `number` after `previous`, in the milestone's own file.
fn create(
    call: &CommandCall<'_>,
    ms: &GraphNode,
    number: Number,
    previous: Option<&str>,
    goal_default: &str,
) -> Result<CommandOutput, String> {
    let name = required(call, "name")?;
    let goal = given(call, "goal")?.unwrap_or(goal_default);
    let criteria = texts(call, "criteria")?.unwrap_or_else(|| vec![TO_BE_PLANNED.to_string()]);
    let id = format!("{}/{}", ms.id, number.name());
    let mut held = fields([
        ("milestone", json!(ms.id)),
        ("goal", json!(goal)),
        ("success_criteria", json!(criteria)),
        ("depends_on", previous.map_or(Value::Null, |p| json!([p]))),
    ]);
    let named = named(name)?;
    held.insert("slug".to_string(), named.slug);
    let mut plan = call.plan();
    plan.create(
        "phase",
        &number.name(),
        &named.title,
        ms.file.as_deref().unwrap_or_default(),
        held,
        Vec::new(),
    );
    Ok(answer(
        call,
        json!({ "wrote": [id], "phase": number.name() }),
        format!(
            "phase {} \"{}\" added to {}\n",
            number.name(),
            named.title,
            ms.id
        ),
        Some(&plan),
    ))
}

/// The last integer phase and the number a new one takes after it.
pub(super) fn next_number<'p, 'a>(all: &'p [Phase<'a>]) -> (Option<&'p Phase<'a>>, Number) {
    let last = all
        .iter()
        .filter(|p| !p.number.backlog() && p.number.decimal.is_none())
        .max_by_key(|p| p.number);
    let number = Number {
        whole: last.map_or(1, |p| p.number.whole + 1),
        decimal: None,
        width: last.map_or(2, |p| p.number.width),
    };
    (last, number)
}

fn add(call: &CommandCall<'_>, ms: &GraphNode, all: &[Phase<'_>]) -> Result<CommandOutput, String> {
    let (last, number) = next_number(all);
    create(
        call,
        ms,
        number,
        last.map(|p| p.node.id.as_str()),
        TO_BE_PLANNED,
    )
}

/// Adds a backlog phase at the least `999.n` (n ≥ 1) no phase of the milestone holds, depending on nothing: upstream
/// scans the roadmap's `999.x` headings for that number.
fn backlog(
    call: &CommandCall<'_>,
    ms: &GraphNode,
    all: &[Phase<'_>],
) -> Result<CommandOutput, String> {
    let taken = |k: u32| {
        all.iter()
            .any(|p| p.number.backlog() && p.number.decimal == Some(k))
    };
    let k = (1..).find(|k| !taken(*k)).unwrap_or(1);
    let number = Number {
        whole: 999,
        decimal: Some(k),
        width: 3,
    };
    create(call, ms, number, None, TO_BE_PLANNED)
}

fn insert(
    call: &CommandCall<'_>,
    ms: &GraphNode,
    all: &[Phase<'_>],
    after: &str,
) -> Result<CommandOutput, String> {
    let after = target(call, ms, all, after)?;
    let taken = |k: u32| {
        all.iter()
            .any(|p| p.number.whole == after.number.whole && p.number.decimal == Some(k))
    };
    let k = (1..).find(|k| !taken(*k)).unwrap_or(1);
    let number = Number {
        decimal: Some(k),
        ..after.number
    };
    create(call, ms, number, Some(&after.node.id), URGENT)
}

fn edit(
    call: &CommandCall<'_>,
    ms: &GraphNode,
    all: &[Phase<'_>],
    name: &str,
) -> Result<CommandOutput, String> {
    let phase = target(call, ms, all, name)?;
    let mut plan = call.plan();
    let mut set = Vec::new();
    if let Some(v) = given(call, "name")? {
        // as `create` writes them: a new name retitles the phase and rewrites its slug. A branch already cut under the
        // old slug keeps its name: the phase's computed `branch` names the new slug, so the next execute-phase opens
        // the branch of the new name and `milestone_branches` lists it, not the old one; `git branch -m` moves the
        // work.
        let named = named(v)?;
        plan.retitle(&phase.node.id, &named.title);
        plan.set(&phase.node.id, "slug", named.slug);
        set.extend(["title", "slug"]);
    }
    if let Some(v) = given(call, "goal")? {
        plan.set(&phase.node.id, "goal", v);
        set.push("goal");
    }
    if let Some(v) = texts(call, "criteria")? {
        plan.set(&phase.node.id, "success_criteria", json!(v));
        set.push("success_criteria");
    }
    if let Some(names) = texts(call, "depends_on")? {
        let ids = names
            .iter()
            .map(|n| dependency(call, ms, all, n))
            .collect::<Result<Vec<_>, _>>()?;
        plan.set(&phase.node.id, "depends_on", json!(ids));
        set.push("depends_on");
    }
    if set.is_empty() {
        return Err("--edit sets nothing: give --name, --goal, --criteria or --depends-on".into());
    }
    Ok(answer(
        call,
        json!({ "wrote": [phase.node.id], "set": set }),
        format!(
            "phase {} of {}: set {}\n",
            phase.number.name(),
            ms.id,
            set.join(", ")
        ),
        Some(&plan),
    ))
}

fn phase(call: &CommandCall<'_>) -> Result<CommandOutput, String> {
    let ms = milestone(call)?;
    let all = phases(call, ms);
    let chosen: Vec<&str> = ["insert", "remove", "edit", "promote"]
        .into_iter()
        .filter(|a| call.str(a).is_some())
        .collect();
    if call.flag("backlog") {
        return match chosen.as_slice() {
            [] => backlog(call, ms, &all),
            many => Err(format!(
                "--backlog adds a phase: it takes no --{}",
                many.join(", --")
            )),
        };
    }
    match chosen.as_slice() {
        [] => add(call, ms, &all),
        ["insert"] => insert(call, ms, &all, required(call, "insert")?),
        ["remove"] => remove::remove(call, ms, &all, required(call, "remove")?),
        ["edit"] => edit(call, ms, &all, required(call, "edit")?),
        ["promote"] => promote::promote(call, ms, &all, required(call, "promote")?),
        many => Err(format!("one action at a time: {}", many.join(", "))),
    }
}

pub fn declare(c: &mut ContributionsBuilder) {
    c.command("phase", |cmd| {
        cmd.description("Add, insert, remove, edit or promote a phase of the roadmap; a removal renumbers the later phases in one edit plan")
            .writes()
            .arg("milestone", |a| {
                a.description("the milestone (default: the only one still open)");
            })
            .arg("insert", |a| {
                a.description("insert a decimal phase after this phase (02 makes 02.1, or the first free decimal)");
            })
            .arg("remove", |a| {
                a.description("remove this phase that has not started, and renumber the later ones");
            })
            .arg("edit", |a| {
                a.description("edit this phase: its name, goal, criteria or dependencies");
            })
            .arg("promote", |a| {
                a.description("promote this backlog phase (999.1) to the next number of the milestone, children included");
            })
            .arg("backlog", |a| {
                a.flag().description("add the phase to the backlog at the first free 999.x number");
            })
            .arg("name", |a| {
                a.description("the phase's name, its title (required to add or insert; editing it retitles the phase)");
            })
            .arg("goal", |a| {
                a.description("the phase's goal");
            })
            .arg("criteria", |a| {
                a.description("the success criteria, as a JSON list of strings");
            })
            .arg("depends_on", |a| {
                a.description("what it depends on, as a JSON list of phase numbers (when editing a phase)");
            })
            .arg("force", |a| {
                a.flag().description("remove a phase that has plans with summaries or commits");
            })
            .handler(|call| run(call, phase));
    });
}
