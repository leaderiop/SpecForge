//! The taskboard's SpecForge twin of its plans, and the gate-cutover twin, against what gsd-tools says
//! (parity suite): `phase-plan-index`, `verify plan-structure` and the plan-time `check` gates. The goldens come from
//! `record.sh` (taskboard, `gsd/parity/goldens/taskboard`, recorded on gsd-core 1.24.0) and from gsd-core's own
//! `tests/fixtures/gate-cutover/` (the other project).

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

use super::accounted::accounted;
use crate::harness::{Project, project, taskboard};

fn parity(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parity")
        .join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("read {}: {e}", full.display()))
}

fn json(text: &str, what: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{what} is JSON: {e}"))
}

fn golden(name: &str) -> Value {
    json(&parity(&format!("goldens/taskboard/{name}.json")), name)
}

/// What a gate-cutover golden printed on stdout.
pub(super) fn printed(name: &str) -> Value {
    let file = json(
        &parity(&format!(
            "upstream/v{}/gate-cutover/{name}.json",
            gsd_kit::tracked_version!()
        )),
        name,
    );
    json(file["stdout"].as_str().expect("a stdout"), name)
}

/// The nodes `specforge query <name> --depth 1` prints.
fn neighbours(p: &Project, name: &str) -> Vec<Value> {
    let run = p.run(&["query", name, "--depth", "1", "--format", "json"]);
    assert_eq!(run.code, 0, "query {name}: {}", run.all());
    json(&run.stdout, name)["nodes"]
        .as_array()
        .expect("nodes")
        .clone()
}

/// `(code, entity, message)` of every `gsd/` diagnostic of `check`.
pub(super) fn diagnostics(p: &Project) -> Vec<(String, String, String)> {
    let run = p.run(&["check", "--format", "json"]);
    json(&run.stdout, "check")
        .as_array()
        .expect("a list")
        .iter()
        .filter(|d| d["code"].as_str().is_some_and(|c| c.starts_with("gsd/")))
        .map(|d| {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
            (
                text(&d["code"]),
                text(&d["data"]["entity"]),
                text(&d["message"]),
            )
        })
        .collect()
}

fn with_code<'a>(
    found: &'a [(String, String, String)],
    code: &'a str,
) -> impl Iterator<Item = &'a (String, String, String)> {
    found.iter().filter(move |(c, ..)| c == code)
}

/// The text between the first pair of backticks: the verify command a message names.
fn command_of(message: &str) -> String {
    message
        .split('`')
        .nth(1)
        .unwrap_or_else(|| panic!("no command in {message}"))
        .to_string()
}

fn names(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|v| v.as_str().expect("a string").to_string())
        .collect()
}

/// The twin's plans of `phase` (`v1.0/01`), in id order, each with its fields and whether its summary counts as
/// one: gsd-tools reads a summary that says `blocked` as no completion record (`phase.cts`, #4628).
fn twin_plans(p: &Project, phase: &str) -> Vec<(String, Value, bool)> {
    let mut plans: Vec<(String, Value, bool)> = neighbours(p, phase)
        .iter()
        .filter(|n| n["kind"] == "plan")
        .map(|plan| {
            let id = plan["id"].as_str().expect("an id");
            let summarized = neighbours(p, id).iter().any(|n| {
                n["kind"] == "summary"
                    && n["fields"]["plan"] == id
                    && n["fields"]["status"]
                        .as_str()
                        .is_none_or(|s| !s.eq_ignore_ascii_case("blocked"))
            });
            let name = id.rsplit('/').next().expect("a name").to_string();
            (name, plan["fields"].clone(), summarized)
        })
        .collect();
    plans.sort_by(|a, b| a.0.cmp(&b.0));
    plans
}

/// `phase-plan-index <phase>` as the twin answers it, every field from its graph: the plans, their waves and
/// dependencies, the summaries, halt propagation (a plan whose computed status is `halted` blocks every plan that
/// depends on it, at any depth: `blocked_by`), and readiness (not blocked, and every dependency summarized).
fn twin_index(p: &Project, phase: &str) -> Value {
    let plans = twin_plans(p, phase);
    let by_name: std::collections::BTreeMap<&str, &(String, Value, bool)> =
        plans.iter().map(|plan| (plan.0.as_str(), plan)).collect();
    let depends =
        |fields: &Value| -> Vec<String> { fields.get("depends_on").map(names).unwrap_or_default() };
    let halted = |fields: &Value| fields["status"] == "halted";
    let blocked_by = |fields: &Value| -> Vec<String> {
        let (mut found, mut seen) = (BTreeSet::new(), BTreeSet::new());
        let mut todo = depends(fields);
        while let Some(dep) = todo.pop() {
            if !seen.insert(dep.clone()) {
                continue;
            }
            if let Some((_, dep_fields, _)) = by_name.get(dep.as_str()) {
                if halted(dep_fields) {
                    found.insert(dep.clone());
                }
                todo.extend(depends(dep_fields));
            }
        }
        found.into_iter().collect()
    };
    let (mut listed, mut waves) = (Vec::new(), serde_json::Map::new());
    let (mut incomplete, mut runnable, mut ready_plans) = (Vec::new(), Vec::new(), Vec::new());
    for (name, fields, summarized) in &plans {
        let blockers = blocked_by(fields);
        // The twin's computed status says the same of a plan with no summary (a summary's status comes first).
        if !summarized {
            assert_eq!(
                fields["status"] == "blocked",
                !blockers.is_empty(),
                "{name} status"
            );
        }
        let steps = neighbours(p, &format!("{phase}/{name}"))
            .iter()
            .filter(|n| n["kind"] == "task" || n["kind"] == "checkpoint")
            .count();
        let mut plan = serde_json::json!({
            "id": name,
            "wave": fields["wave"],
            "depends_on": depends(fields),
            "autonomous": fields["autonomous"],
            "gap_closure": fields.get("gap_closure").is_some_and(|g| g != &serde_json::json!([])),
            "objective": fields["objective"],
            "files_modified": fields["files_modified"],
            "files_deleted": fields.get("files_deleted").cloned().unwrap_or(serde_json::json!([])),
            "agent_hint": fields["agent_hint"],
            // Informational on both sides: the twin's plan carries the string and no rule reads it
            // (ACCEPTANCE.md `[executor-runtime-informational]`).
            "executor_runtime": fields["executor_runtime"],
            "task_count": steps,
            "has_summary": summarized,
            "halted": halted(fields),
            "blocked_by": blockers,
        });
        if !summarized {
            let ready = blockers.is_empty()
                && depends(fields)
                    .iter()
                    .all(|dep| by_name.get(dep.as_str()).is_some_and(|d| d.2));
            plan["ready"] = ready.into();
            incomplete.push(name.clone());
            if blockers.is_empty() {
                runnable.push(name.clone());
            }
            if ready {
                ready_plans.push(name.clone());
            }
        }
        listed.push(plan);
        waves
            .entry(fields["wave"].to_string())
            .or_insert_with(|| serde_json::json!([]))
            .as_array_mut()
            .expect("a wave")
            .push(name.clone().into());
    }
    serde_json::json!({
        "phase": phase.rsplit('/').next().expect("a number"),
        "plans": listed,
        "waves": waves,
        "incomplete": incomplete,
        "runnable": runnable,
        "ready_plans": ready_plans,
        "has_checkpoints": plans.iter().any(|(_, fields, _)| fields["autonomous"] == false),
    })
}

/// Every field `phase-plan-index` answers is the twin's answer, compared whole.
#[test]
fn taskboard_waves_match() {
    let p = taskboard();
    // The twin checks clean (no E201, W204, W406 or E083): only the judged rules report, on every plan.
    p.check_exact(&[]);
    for (index, phase) in [
        ("phase-plan-index-1", "v1.0/01"),
        ("phase-plan-index-2", "v1.0/02"),
    ] {
        assert_eq!(twin_index(&p, phase), golden(index), "{index}");
    }
}

/// `check --format json`'s diagnostics, whole.
pub(super) fn checked(p: &Project) -> Vec<Value> {
    let run = p.run(&["check", "--format", "json"]);
    json(&run.stdout, "check")
        .as_array()
        .expect("a list")
        .clone()
}

/// The entity a diagnostic is on: its `data.entity`, else the first id its message quotes.
pub(super) fn entity_of(d: &Value) -> String {
    d["data"]["entity"]
        .as_str()
        .map(String::from)
        .or_else(|| d["message"].as_str()?.split('\'').nth(1).map(String::from))
        .unwrap_or_default()
}

/// The messages of the diagnostics of `severity` on `id` or an entity it scopes, but the judged rules' (a judgement,
/// not a structure: `verify plan-structure` has none).
fn structure_findings(all: &[Value], id: &str, severity: &str) -> Vec<String> {
    all.iter()
        .filter(|d| d["severity"] == severity)
        .filter(|d| !crate::harness::is_judged(d["code"].as_str().unwrap_or_default()))
        .filter(|d| {
            let on = entity_of(d);
            on == id || on.starts_with(&format!("{id}/"))
        })
        .map(|d| d["message"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The frontmatter keys a PLAN.md writes, in the planner template's order, each with whether the twin's plan carries
/// its fact: `fields`, and whether it has a must-have (a `truth`, `artifact` or `key_link`). `plan` is the plan's name
/// and `depends_on` is written `[]` when empty, where the twin leaves the field out; the others follow, in the order
/// `spec/plan.md` lists them.
fn frontmatter_fields(fields: &Value, must_haves: bool) -> Vec<&'static str> {
    let has = |key: &str| fields.get(key).is_some_and(|v| v != &Value::Null);
    let listed = |key: &str| fields.get(key).is_some_and(|v| v != &serde_json::json!([]));
    [
        ("phase", has("phase")),
        ("plan", true),
        ("type", has("type")),
        ("wave", has("wave")),
        ("depends_on", true),
        ("files_modified", has("files_modified")),
        ("autonomous", has("autonomous")),
        ("requirements", listed("requirements")),
        ("must_haves", must_haves),
        ("files_deleted", listed("files_deleted")),
        ("gap_closure", listed("gap_closure")),
        ("agent_hint", has("agent_hint")),
        ("executor_runtime", has("executor_runtime")),
        ("estimate", has("estimate")),
    ]
    .into_iter()
    .filter(|(_, carried)| *carried)
    .map(|(key, _)| key)
    .collect()
}

/// `verify plan-structure` of the plan `<phase>-<n>` as the twin answers it: its diagnostics, its tasks and
/// checkpoints (upstream's `<name>` is `Task <n>: <title>`, the twin's title its text), and its frontmatter facts.
/// Upstream's and the twin's error and warning sentences differ; the fixture has none, so the lists compare equal only
/// when both sides find nothing.
fn twin_structure(p: &Project, all: &[Value], plan: &str) -> Value {
    let id = format!("v1.0/{}/{plan}", &plan[..2]);
    let nodes = neighbours(p, &id);
    let fields = &nodes
        .iter()
        .find(|n| n["id"] == id.as_str())
        .expect("the plan")["fields"];
    let mut steps: Vec<&Value> = nodes
        .iter()
        .filter(|n| n["kind"] == "task" || n["kind"] == "checkpoint")
        .collect();
    steps.sort_by_key(|n| {
        let name = n["id"].as_str().unwrap_or_default();
        let number: String = name
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        number.parse::<u32>().unwrap_or(0)
    });
    let present = |v: &Value| !matches!(v, Value::Null) && v != "" && v != &serde_json::json!([]);
    let tasks: Vec<Value> = steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let f = &step["fields"];
            let kind = f["type"].as_str().unwrap_or_default();
            serde_json::json!({
                "name": format!("Task {}: {}", i + 1, step["title"].as_str().unwrap_or_default()),
                "type": if step["kind"] == "checkpoint" { format!("checkpoint:{kind}") } else { kind.to_string() },
                "hasFiles": present(&f["files"]),
                "hasAction": present(&f["action"]),
                "hasVerify": present(&f["verify"]) || present(&f["verify_text"]) || present(&f["verify_human"]),
                "hasDone": present(&f["done"]),
            })
        })
        .collect();
    let must_haves = nodes.iter().any(|n| {
        ["truth", "artifact", "key_link"].contains(&n["kind"].as_str().unwrap_or_default())
            && n["fields"]["plan"] == id.as_str()
    });
    let errors = structure_findings(all, &id, "Error");
    serde_json::json!({
        "valid": errors.is_empty(),
        "errors": errors,
        "warnings": structure_findings(all, &id, "Warning"),
        "task_count": tasks.len(),
        "tasks": tasks,
        "frontmatter_fields": frontmatter_fields(fields, must_haves),
    })
}

/// Every field `verify plan-structure` answers, compared with the twin's answer: the structure whole, the baseline
/// notations by what the twin says of them (rules B1, B2).
#[test]
fn taskboard_plan_verdicts_match() {
    let p = taskboard();
    let found = diagnostics(&p);
    let all = checked(&p);
    for plan in ["01-01", "01-02", "02-01"] {
        let verdict = golden(&format!("verify-plan-structure-{plan}"));
        let structure = [
            "valid",
            "errors",
            "warnings",
            "task_count",
            "tasks",
            "frontmatter_fields",
        ];
        let baseline_fields = [
            "baseline_notation_count",
            "baseline_findings",
            "baseline_statuses",
        ];
        let compared: Vec<&str> = structure.iter().chain(&baseline_fields).copied().collect();
        accounted(
            &format!("verify plan-structure {plan}"),
            &verdict,
            &compared,
            &[],
        );
        let twin = twin_structure(&p, &all, plan);
        for field in structure {
            assert_eq!(twin[field], verdict[field], "{plan} {field}");
        }
        assert_eq!(
            baseline(&p, &found, plan),
            Baseline::of(&verdict),
            "{plan}: the baseline notation (rules B1, B2)"
        );
    }
    // The plan-time gates stay silent on the taskboard (`parity_gates` compares their verdicts).
    let silent: BTreeSet<&str> = [
        "gsd/E303", "gsd/E307", "gsd/W308", "gsd/W309", "gsd/E320", "gsd/E507", "gsd/W324",
        "gsd/W317", "gsd/E310",
    ]
    .into();
    let stray: Vec<_> = found
        .iter()
        .filter(|(c, ..)| silent.contains(c.as_str()))
        .collect();
    assert!(stray.is_empty(), "{stray:#?}");
}

/// What `verify plan-structure` says of a plan's baseline notations (#4309), in the terms the twin answers them.
#[derive(Debug, PartialEq)]
struct Baseline {
    /// `baseline_notation_count`: the notations read whole.
    notations: u64,
    /// The B1 findings (`baseline_findings` with rule `B1`): `gsd/E325`.
    b1: u64,
    /// A B2 finding or an unreadable notation (`baseline_statuses`): `gsd/W326` covers both.
    b2_or_unreadable: bool,
}

impl Baseline {
    fn of(verdict: &Value) -> Self {
        let findings = verdict["baseline_findings"].as_array().expect("findings");
        let rule = |r: &str| findings.iter().filter(|f| f["rule"] == r).count() as u64;
        let statuses = verdict["baseline_statuses"].as_array().expect("statuses");
        Self {
            notations: verdict["baseline_notation_count"]
                .as_u64()
                .expect("a count"),
            b1: rule("B1"),
            b2_or_unreadable: rule("B2") > 0 || !statuses.is_empty(),
        }
    }
}

/// The twin's answer for the plan `<phase>-<n>`: the notation openers in its tasks' criteria zones (`acceptance`,
/// `verify`, `verify_text`, `verify_human`, as the `criterion_baseline` pass reads them), each read whole when no
/// `gsd/W326` reports one unreadable, and the pass's diagnostics on its tasks.
fn baseline(p: &Project, found: &[(String, String, String)], plan: &str) -> Baseline {
    fn leaves(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) => out.push(s.clone()),
            Value::Array(items) => items.iter().for_each(|i| leaves(i, out)),
            Value::Object(map) => map.values().for_each(|i| leaves(i, out)),
            _ => {}
        }
    }
    let id = format!("v1.0/{}/{plan}", &plan[..2]);
    let opener = regex::Regex::new(r"\[[ \t]*HEAD[ \t]*=").expect("a regex");
    let mut zones = Vec::new();
    for task in neighbours(p, &id).iter().filter(|n| n["kind"] == "task") {
        let fields = &task["fields"];
        for field in ["acceptance", "verify_text", "verify_human"] {
            leaves(&fields[field], &mut zones);
        }
        for row in fields["verify"].as_array().into_iter().flatten() {
            for member in ["automated", "fails_when"] {
                leaves(&row[member], &mut zones);
            }
        }
    }
    let on_plan = |code: &str| {
        with_code(found, code)
            .filter(|(_, entity, _)| entity.starts_with(&format!("{id}/")))
            .count() as u64
    };
    Baseline {
        notations: zones
            .iter()
            .map(|z| opener.find_iter(z).count() as u64)
            .sum(),
        b1: on_plan("gsd/E325"),
        b2_or_unreadable: on_plan("gsd/W326") > 0,
    }
}

/// `p` without the first `decision <name> ` block of `spec/discuss.spec`.
pub(super) fn without_decision(p: &Project, name: &str) {
    let text = p.read("spec/discuss.spec");
    let start = text
        .find(&format!("decision {name} "))
        .unwrap_or_else(|| panic!("no decision {name}"));
    let end = start + text[start..].find("\n}\n").expect("a block end") + 3;
    let end = end + text[end..].len() - text[end..].trim_start_matches('\n').len();
    p.write(
        "spec/discuss.spec",
        &format!("{}{}", &text[..start], &text[end..]),
    );
}

/// The decision each E310 names: the finding is on the phase, and its message names the decision first.
pub(super) fn e310_ids(p: &Project) -> Vec<String> {
    diagnostics(p)
        .iter()
        .filter(|(c, ..)| c == "gsd/E310")
        .map(|(_, _, message)| {
            let decision = message.split('\'').nth(1).unwrap_or_default();
            decision.rsplit('/').next().unwrap_or_default().to_string()
        })
        .collect()
}

#[test]
fn gate_cutover_plan_verdicts_reproduce() {
    let p = project("gate_cutover");
    let mut codes = p.codes();
    codes.sort();
    assert_eq!(
        codes,
        [
            "gsd/E301", "gsd/E310", "gsd/E320", "gsd/E507", "gsd/W317", "gsd/W317"
        ]
    );

    // Decision coverage: the uncovered ids are the decisions the E310s name. The project's plans cite their decisions
    // by id in their prose, as upstream's fixture does; the verdicts' items are equal.
    let uncovered: Vec<String> = printed("decision-coverage-plan-uncovered")["uncovered"]
        .as_array()
        .expect("uncovered")
        .iter()
        .map(|d| d["id"].as_str().expect("an id").to_string())
        .collect();
    assert_eq!(uncovered, ["D-03"]);
    assert_eq!(e310_ids(&p), uncovered);

    let found = diagnostics(&p);
    // Verify command paths: the blocker rows are the E320s; the clean phase has none.
    let paths = printed("verify-command-paths-phase-findings");
    let blockers: BTreeSet<(String, String)> = paths["commands"]
        .as_array()
        .expect("commands")
        .iter()
        .filter(|c| c["severity"] == "blocker")
        .map(|c| {
            assert_eq!(c["reason"], "missing_dir");
            (
                c["command"].as_str().expect("a command").to_string(),
                c["rawTarget"]
                    .as_str()
                    .expect("a target")
                    .trim_start_matches("./")
                    .to_string(),
            )
        })
        .collect();
    let twin: BTreeSet<(String, String)> = with_code(&found, "gsd/E320")
        .map(|(_, _, m)| {
            assert!(m.contains("is not a directory"), "{m}");
            (
                command_of(m),
                m.split("but '")
                    .nth(1)
                    .and_then(|r| r.split('\'').next())
                    .unwrap_or_default()
                    .to_string(),
            )
        })
        .collect();
    assert_eq!(twin, blockers, "E320 against the blocker rows");
    assert_eq!(
        printed("verify-command-paths-phase-clean")["counts"]["blocker"],
        0
    );

    // Failing directions: the `missing` rows are the E507s; the clean phase has none.
    let missing: BTreeSet<String> = printed("verify-failure-directions-phase-findings")["commands"]
        .as_array()
        .expect("commands")
        .iter()
        .filter(|c| c["status"] == "missing")
        .map(|c| c["command"].as_str().expect("a command").to_string())
        .collect();
    let twin: BTreeSet<String> = with_code(&found, "gsd/E507")
        .map(|(_, _, m)| command_of(m))
        .collect();
    assert_eq!(twin, missing, "E507 against the missing rows");
    assert_eq!(
        printed("verify-failure-directions-phase-clean")["counts"]["blocker"],
        0
    );
    assert!(
        found
            .iter()
            .all(|(c, entity, _)| !(c == "gsd/E320" || c == "gsd/E507")
                || !entity.starts_with("v1.0/03/")),
        "the clean phase has no finding"
    );

    // The gap golden's summary is the W317 message's prefix, byte for byte: typed `requirements` and the decision ids
    // the plans cite here, upstream's word search in the plans' text, the same items.
    let summary = printed("gap-analysis-plan-post-enabled")["summary"]
        .as_str()
        .expect("a summary")
        .to_string();
    assert!(
        with_code(&found, "gsd/W317")
            .any(|(_, entity, m)| entity == "v1.0/04" && m.starts_with(&summary)),
        "{summary} in {found:#?}"
    );
}

#[test]
fn gate_cutover_variants_reproduce_the_other_verdicts() {
    // All covered: CONTEXT-allcovered.md drops D-03.
    let p = project("gate_cutover");
    without_decision(&p, "D-03");
    let all = printed("decision-coverage-plan-all-covered");
    assert_eq!(
        (all["passed"].clone(), all["uncovered"].clone()),
        (true.into(), serde_json::json!([]))
    );
    assert!(e310_ids(&p).is_empty());

    // No trackable decisions at all.
    let p = project("gate_cutover");
    for name in ["D-03", "D-02", "D-01"] {
        without_decision(&p, name);
    }
    let none = printed("decision-coverage-plan-no-trackable");
    assert_eq!(
        (none["skipped"].clone(), none["total"].clone()),
        (true.into(), 0.into())
    );
    assert!(e310_ids(&p).is_empty());

    // The gate off.
    let p = project("gate_cutover");
    p.settings(serde_json::json!({ "workflow.context_coverage_gate": false }));
    let off = printed("decision-coverage-plan-disabled");
    assert_eq!(
        (off["skipped"].clone(), off["total"].clone()),
        (true.into(), 0.into())
    );
    assert!(e310_ids(&p).is_empty());

    // The gap gate off.
    let p = project("gate_cutover");
    p.settings(serde_json::json!({ "workflow.post_planning_gaps": false }));
    assert_eq!(printed("gap-analysis-plan-post-disabled")["enabled"], false);
    assert!(with_code(&diagnostics(&p), "gsd/W317").next().is_none());
}
