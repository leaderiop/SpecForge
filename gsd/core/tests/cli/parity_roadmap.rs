//! The taskboard's SpecForge twin against what gsd-tools says about its `.planning/` (parity suite, "scenario";
//! `gsd/parity/goldens/taskboard`, recorded on gsd-core 1.24.0):
//! the phases `roadmap analyze` lists, the requirements `REQUIREMENTS.md` defines and the mapping `ROADMAP.md` makes.
//! Every field `roadmap analyze` answers is compared or named with the reason the twin does not carry it. A mismatch
//! prints the GSD field and the SpecForge value.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::accounted::accounted;
use super::parity_ledger::{TwinPhase, answer};
use crate::harness::taskboard;

fn parity(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parity")
        .join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("read {}: {e}", full.display()))
}

/// GSD's `2`, `02.1` as the twin writes them: the integer part on two digits.
pub(super) fn padded(number: &str) -> String {
    match number.split_once('.') {
        Some((whole, part)) => format!("{whole:0>2}.{part}"),
        None => format!("{number:0>2}"),
    }
}

/// `02.1` as `roadmap_record` keys it: each segment's leading zeros folded (`2.1`; roadmap.cts `foldPhaseId`).
fn folded(number: &str) -> String {
    number
        .split('.')
        .map(|s| {
            let t = s.trim_start_matches('0');
            if t.is_empty() { "0" } else { t }
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// `Phase 2` -> `["02"]`; `Nothing (first phase)` -> `[]`.
pub(super) fn depends(text: &str) -> Vec<String> {
    text.strip_prefix("Phase ")
        .map(|rest| {
            rest.split(',')
                .map(|n| padded(n.trim().trim_start_matches("Phase ")))
                .collect()
        })
        .unwrap_or_default()
}

/// `phase number -> requirement ids` from `ROADMAP.md`'s "Phase Details".
fn roadmap_requirements() -> BTreeMap<String, Vec<String>> {
    let roadmap = parity("fixtures/taskboard/.planning/ROADMAP.md");
    let mut found = BTreeMap::new();
    let mut phase = None;
    for line in roadmap.lines() {
        if let Some(heading) = line.strip_prefix("### Phase ") {
            phase = heading.split(':').next().map(padded);
        } else if let (Some(number), Some(ids)) = (&phase, line.strip_prefix("**Requirements**:")) {
            let ids = ids
                .trim()
                .trim_matches(|c| c == '[' || c == ']')
                .split(',')
                .map(str::trim)
                .filter(|id| !id.is_empty() && *id != "TBD")
                .map(String::from)
                .collect();
            found.insert(number.clone(), ids);
        }
    }
    found
}

/// `id -> v1 | v2` from `REQUIREMENTS.md`'s bold ids under the "v1" and "v2" headings.
fn defined_requirements() -> BTreeMap<String, &'static str> {
    let text = parity("fixtures/taskboard/.planning/REQUIREMENTS.md");
    let mut tier = "";
    let mut found = BTreeMap::new();
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            tier = if heading.starts_with("v1") {
                "v1"
            } else if heading.starts_with("v2") {
                "v2"
            } else {
                ""
            };
        } else if let Some(rest) = line
            .split("**")
            .nth(1)
            .filter(|_| !tier.is_empty() && line.starts_with("- "))
        {
            found.insert(rest.to_string(), tier);
        }
    }
    found
}

/// The `Out of Scope` table of `REQUIREMENTS.md`: the reason of each row (a row has no id in GSD).
fn out_of_scope_reasons() -> Vec<String> {
    let text = parity("fixtures/taskboard/.planning/REQUIREMENTS.md");
    let mut reasons: Vec<String> = gsd_kit::markdown::tables(&text)
        .into_iter()
        .find(|t| t.heading == "Out of Scope")
        .map(|t| t.rows)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|cells| cells.get(1).cloned())
        .collect();
    reasons.sort();
    reasons
}

fn query(p: &crate::harness::Project, args: &[&str]) -> Value {
    let mut full = vec!["query"];
    full.extend_from_slice(args);
    full.extend_from_slice(&["--format", "json"]);
    let run = p.run(&full);
    assert_eq!(run.code, 0, "{full:?}: {}", run.all());
    serde_json::from_str(&run.stdout)
        .unwrap_or_else(|e| panic!("{full:?} is JSON ({e}): {}", run.all()))
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn taskboard_roadmap_matches_gsd_tools() {
    let p = taskboard();
    // The twin checks clean (no E201, W204, W406 or E083): only the judged rules report, on every plan.
    p.check_exact(&[]);

    let golden: Value =
        serde_json::from_str(&parity("goldens/taskboard/roadmap-analyze.json")).expect("golden");
    let mapping = roadmap_requirements();
    let graph = query(&p, &["v1.0", "--kinds", "phase", "--depth", "1"]);
    let twin: BTreeMap<String, &Value> = graph["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .filter(|n| n["kind"] == "phase")
        .map(|n| {
            (
                n["id"]
                    .as_str()
                    .expect("an id")
                    .trim_start_matches("v1.0/")
                    .to_string(),
                n,
            )
        })
        .collect();

    let mut mismatches = Vec::new();
    let gsd_phases = golden["phases"].as_array().expect("phases");
    let gsd_numbers: Vec<String> = gsd_phases
        .iter()
        .map(|g| padded(g["number"].as_str().expect("a number")))
        .collect();
    let twin_numbers: Vec<String> = twin.keys().cloned().collect();
    if gsd_numbers != twin_numbers {
        mismatches.push(format!(
            "phases: GSD {gsd_numbers:?} != SpecForge {twin_numbers:?}"
        ));
    }
    for gsd in gsd_phases {
        let number = padded(gsd["number"].as_str().expect("a number"));
        let Some(node) = twin.get(&number) else {
            continue;
        };
        let fields = &node["fields"];
        let mut compare = |what: &str, gsd_value: String, twin_value: String| {
            if gsd_value != twin_value {
                mismatches.push(format!(
                    "phase {number} {what}: GSD {gsd_value:?} != SpecForge {twin_value:?}"
                ));
            }
        };
        // GSD's heading name is the phase's title (ADR 0387).
        compare(
            "name",
            gsd["name"].as_str().unwrap_or_default().into(),
            node["title"].as_str().unwrap_or_default().into(),
        );
        compare(
            "goal",
            gsd["goal"].as_str().unwrap_or_default().into(),
            fields["goal"].as_str().unwrap_or_default().into(),
        );
        compare(
            "depends_on",
            format!(
                "{:?}",
                depends(gsd["depends_on"].as_str().unwrap_or_default())
            ),
            format!("{:?}", strings(&fields["depends_on"])),
        );
        compare(
            "requirements",
            format!("{:?}", mapping.get(&number).cloned().unwrap_or_default()),
            format!("{:?}", strings(&fields["requirements"])),
        );
    }

    // `roadmap_record`: whether every ROADMAP.md record of a phase (its checklist entry, its table cell) reads complete,
    // keyed by the number with each segment's leading zeros folded (`2`, `2.1`). The twin's record of a phase is its
    // computed status: `complete` or not.
    let record = golden["roadmap_record"]
        .as_object()
        .expect("roadmap_record");
    let mut unrecorded = Vec::new();
    for gsd in gsd_phases {
        let number = padded(gsd["number"].as_str().expect("a number"));
        let complete = twin
            .get(&number)
            .is_some_and(|n| n["fields"]["status"] == "complete");
        match record.get(&folded(&number)) {
            Some(done) if *done != Value::Bool(complete) => mismatches.push(format!(
                "phase {number} roadmap_record: GSD {done} != SpecForge {complete}"
            )),
            Some(_) => {}
            None => unrecorded.push(number),
        }
    }
    // gsd-tools keeps no record of a phase with neither a checklist entry nor a table row ("absent = no record",
    // roadmap.cts #5221): the fixture's ROADMAP.md names the inserted 02.1 in its Phase Details only. The twin has no
    // checklist to leave a phase out of, so this is the one phase its status answers and gsd-tools does not.
    assert_eq!(unrecorded, ["02.1"], "the phases roadmap_record leaves out");
    if record.len() + unrecorded.len() != gsd_phases.len() {
        mismatches.push(format!(
            "roadmap_record names a phase roadmap analyze does not list: {record:?}"
        ));
    }

    // Every other field of each phase, and the totals, as the ledger twin answers them (`parity_ledger`): the counts
    // from `plans_complete`, the context and research beside the phase, gsd-tools' `toDiskStatus` over the computed
    // status, and the checkbox as the computed `complete`.
    accounted(
        "roadmap analyze",
        &golden,
        &[
            "milestones",
            "phases",
            "phase_count",
            "completed_phases",
            "total_plans",
            "total_summaries",
            "progress_percent",
            "current_phase",
            "next_phase",
            "roadmap_record",
        ],
        &[
            (
                "progress_scope",
                "how much of ROADMAP.md gsd-tools could read; the twin answers from the whole graph",
            ),
            (
                "scope",
                "how much of ROADMAP.md gsd-tools could read; the twin answers from the whole graph",
            ),
            (
                "checkbox_conflict",
                "a ROADMAP.md checkbox that disagrees with a phase directory; a twin phase has one computed status \
                 and no checkbox",
            ),
            (
                "missing_phase_details",
                "a checklist phase with no Phase Details section; a twin phase is one entity",
            ),
        ],
    );
    let mut twin_phases = Vec::new();
    for gsd in gsd_phases {
        let number = padded(gsd["number"].as_str().expect("a number"));
        accounted(
            &format!("roadmap analyze phase {number}"),
            gsd,
            &[
                "number",
                "name",
                "goal",
                "mode",
                "depends_on",
                "plan_count",
                "summary_count",
                "has_context",
                "has_research",
                "disk_status",
                "roadmap_complete",
            ],
            &[
                (
                    "context_read_error",
                    "an error reading NN-CONTEXT.md; the twin reads no file",
                ),
                (
                    "context_scope",
                    "how much of NN-CONTEXT.md gsd-tools could read; the twin reads no file",
                ),
            ],
        );
        let phase = TwinPhase::of(&p, &format!("v1.0/{number}"));
        let (summaries, plans) = phase.counts();
        let mut compare = |what: &str, gsd_value: &Value, twin_value: Value| {
            if *gsd_value != twin_value {
                mismatches.push(format!(
                    "phase {number} {what}: GSD {gsd_value} != SpecForge {twin_value}"
                ));
            }
        };
        compare("mode", &gsd["mode"], phase.fields["mode"].clone());
        compare("plan_count", &gsd["plan_count"], plans.into());
        compare("summary_count", &gsd["summary_count"], summaries.into());
        compare("has_context", &gsd["has_context"], phase.has_context.into());
        compare(
            "has_research",
            &gsd["has_research"],
            phase.has_research.into(),
        );
        compare(
            "disk_status",
            &gsd["disk_status"],
            phase.disk_status().into(),
        );
        compare(
            "roadmap_complete",
            &gsd["roadmap_complete"],
            (phase.status() == "complete").into(),
        );
        twin_phases.push((gsd["number"].clone(), phase));
    }
    // gsd-tools' current phase is the first planned, partial or executed one, its next the first not started one.
    let first = |of: &[&str]| {
        twin_phases
            .iter()
            .find(|(_, t)| of.contains(&t.disk_status()))
            .map_or(Value::Null, |(number, _)| number.clone())
    };
    let milestone = p.fields_of("v1.0")["progress"].clone();
    for (what, twin_value) in [
        ("current_phase", first(&["planned", "partial", "executed"])),
        (
            "next_phase",
            first(&["empty", "no_directory", "discussed", "researched"]),
        ),
        ("phase_count", milestone["phases"].clone()),
        ("completed_phases", milestone["phases_complete"].clone()),
        ("total_plans", milestone["plans"].clone()),
        ("total_summaries", milestone["plans_complete"].clone()),
        (
            "progress_percent",
            answer(&p, "progress-report")["percent"].clone(),
        ),
    ] {
        if golden[what] != twin_value {
            mismatches.push(format!(
                "{what}: GSD {} != SpecForge {twin_value}",
                golden[what]
            ));
        }
    }

    for (id, tier) in defined_requirements() {
        let node = query(&p, &[&id, "--depth", "0"]);
        let found = node["nodes"][0]["fields"]["tier"]
            .as_str()
            .unwrap_or("(missing)")
            .to_string();
        if found != tier {
            mismatches.push(format!(
                "requirement {id} tier: GSD {tier:?} != SpecForge {found:?}"
            ));
        }
    }

    // What the twin holds beyond the phases: every requirement GSD lists, the out-of-scope rows with their reasons, and
    // the one milestone SpecForge needs where GSD's project is milestone-less (`"milestones": []`, a fixture README note).
    let export = p.run(&["export", "--format", "graph"]);
    let all: Value = serde_json::from_str(&export.stdout)
        .unwrap_or_else(|e| panic!("export is JSON ({e}): {}", export.all()));
    let of_kind = |kind: &str| -> Vec<&Value> {
        all["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|n| n["kind"] == kind)
            .collect()
    };
    let mut twin_ids: Vec<String> = of_kind("requirement")
        .iter()
        .filter(|n| n["fields"]["tier"] != "out_of_scope")
        .map(|n| n["id"].as_str().unwrap_or_default().to_string())
        .collect();
    twin_ids.sort();
    let gsd_ids: Vec<String> = defined_requirements().into_keys().collect();
    if twin_ids != gsd_ids {
        mismatches.push(format!(
            "v1 and v2 requirements: GSD {gsd_ids:?} != SpecForge {twin_ids:?}"
        ));
    }
    let mut twin_reasons: Vec<String> = of_kind("requirement")
        .iter()
        .filter(|n| n["fields"]["tier"] == "out_of_scope")
        .map(|n| {
            n["fields"]["reason"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    twin_reasons.sort();
    if twin_reasons != out_of_scope_reasons() {
        mismatches.push(format!(
            "out-of-scope reasons: GSD {:?} != SpecForge {twin_reasons:?}",
            out_of_scope_reasons()
        ));
    }
    if golden["milestones"] != serde_json::json!([]) || of_kind("milestone").len() != 1 {
        mismatches.push(
            "the twin's single milestone is synthetic: GSD's project must stay milestone-less"
                .into(),
        );
    }
    assert!(
        mismatches.is_empty(),
        "the twin differs from gsd-tools:\n{}",
        mismatches.join("\n")
    );
}
