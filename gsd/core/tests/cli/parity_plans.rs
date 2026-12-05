//! The taskboard's SpecForge twin of its plans, and the gate-cutover twin, against what gsd-tools says
//! (parity suite): `phase-plan-index`, `verify plan-structure` and the plan-time `check` gates. The goldens come from
//! `record.sh` (taskboard, `gsd/parity/goldens/taskboard`, recorded on gsd-core 1.24.0) and from gsd-core's own
//! `tests/fixtures/gate-cutover/` (the other project).

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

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

#[test]
fn taskboard_waves_match() {
    let p = taskboard();
    // The twin checks clean (no E201, W204, W406 or E083): only the judged rules report, on every plan.
    p.check_exact(&[]);
    for (index, phase) in [
        ("phase-plan-index-1", "v1.0/01"),
        ("phase-plan-index-2", "v1.0/02"),
    ] {
        let gsd = golden(index);
        let mut waves: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for plan in gsd["plans"].as_array().expect("plans") {
            let id = plan["id"].as_str().expect("an id");
            let nodes = neighbours(&p, &format!("{phase}/{id}"));
            let twin = nodes
                .iter()
                .find(|n| n["id"] == format!("{phase}/{id}"))
                .unwrap_or_else(|| panic!("no plan {id}"));
            let fields = &twin["fields"];
            assert_eq!(fields["wave"], plan["wave"], "{id} wave");
            assert_eq!(fields["autonomous"], plan["autonomous"], "{id} autonomous");
            let depends: Vec<String> = fields.get("depends_on").map(names).unwrap_or_default();
            assert_eq!(
                json(&serde_json::to_string(&depends).expect("json"), "depends"),
                plan["depends_on"],
                "{id} depends_on"
            );
            assert_eq!(
                fields["files_modified"], plan["files_modified"],
                "{id} files_modified"
            );
            assert_eq!(
                fields
                    .get("files_deleted")
                    .cloned()
                    .unwrap_or(Value::Array(vec![])),
                plan["files_deleted"],
                "{id} files_deleted"
            );
            assert_eq!(fields["objective"], plan["objective"], "{id} objective");
            // Informational on both sides: the twin's plan carries the string and no rule reads it
            // (ACCEPTANCE.md `[executor-runtime-informational]`).
            assert_eq!(
                fields["executor_runtime"], plan["executor_runtime"],
                "{id} executor_runtime"
            );
            let steps = nodes
                .iter()
                .filter(|n| n["kind"] == "task" || n["kind"] == "checkpoint")
                .count();
            assert_eq!(steps, plan["task_count"], "{id} tasks and checkpoints");
            waves
                .entry(twin["fields"]["wave"].to_string())
                .or_default()
                .push(id.to_string());
        }
        let expected: std::collections::BTreeMap<String, Vec<String>> = gsd["waves"]
            .as_object()
            .expect("waves")
            .iter()
            .map(|(wave, ids)| (wave.clone(), names(ids)))
            .collect();
        assert_eq!(waves, expected, "{index} waves");
    }
}

#[test]
fn taskboard_plan_verdicts_match() {
    let p = taskboard();
    let found = diagnostics(&p);
    for plan in ["01-01", "01-02", "02-01"] {
        let verdict = golden(&format!("verify-plan-structure-{plan}"));
        assert_eq!(verdict["valid"], true, "{plan}");
        assert_eq!(verdict["errors"], serde_json::json!([]), "{plan}");
        assert_eq!(
            baseline(&p, &found, plan),
            Baseline::of(&verdict),
            "{plan}: the baseline notation (rules B1, B2)"
        );
    }
    // These goldens list no command (every taskboard task has a bare `<verify>`): they prove only 0 blockers. The
    // E320 and E507 proof is the gate-cutover test below.
    for name in ["verify-command-paths", "verify-failure-directions"] {
        for phase in ["1", "2"] {
            let verdict = golden(&format!("{name}-{phase}"));
            assert_eq!(verdict["counts"]["blocker"], 0, "{name}-{phase}");
        }
    }
    for phase in ["1", "2"] {
        let gap = golden(&format!("gap-analysis-plan-post-{phase}"));
        assert_eq!(
            gap["counts"]["uncovered"], 0,
            "gap-analysis-plan-post-{phase}"
        );
    }
    let coverage = golden("decision-coverage-plan-2");
    assert_eq!(
        (coverage["covered"].as_u64(), coverage["total"].as_u64()),
        (Some(3), Some(3))
    );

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
