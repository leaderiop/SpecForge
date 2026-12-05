//! The taskboard's SpecForge twin of phase 1's UAT against what gsd-tools says about `01-UAT.md` (parity
//! suite): `audit-uat`, the UAT's own Summary and frontmatter, and the phase's verification, whose differences from
//! `01-VERIFICATION.md` are named below. The goldens come from `record.sh`
//! (`gsd/parity/goldens/taskboard`, recorded on gsd-core 1.24.0).

use std::path::Path;

use serde_json::Value;

use super::accounted::accounted;
use crate::harness::taskboard;

const SESSION: &str = "v1.0/01/01-UAT";

fn golden(name: &str) -> Value {
    let full = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parity/goldens/taskboard")
        .join(format!("{name}.json"));
    let text =
        std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("read {}: {e}", full.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name} is JSON: {e}"))
}

/// gsd-tools' `categorizeItem` (`src/uat.cts`, v1.24.0) over a twin result and its reason or blocker.
fn category(result: &str, reason: Option<&str>, blocked_by: Option<&str>) -> &'static str {
    let result = result.to_lowercase();
    if result == "blocked" || blocked_by.is_some() {
        let by = blocked_by.unwrap_or_default().to_lowercase();
        return match () {
            _ if by.contains("server") => "server_blocked",
            _ if by.contains("device") || by.contains("physical") => "device_needed",
            _ if ["build", "release", "preview"]
                .iter()
                .any(|w| by.contains(w)) =>
            {
                "build_needed"
            }
            _ if ["third party", "third-party", "twilio", "stripe"]
                .iter()
                .any(|w| by.contains(w)) =>
            {
                "third_party"
            }
            _ => "blocked",
        };
    }
    if result == "skipped" {
        let why = reason.unwrap_or_default().to_lowercase();
        return match () {
            _ if why
                .trim_start_matches(['"', '\''])
                .starts_with("deferred follow-up") =>
            {
                "deferred"
            }
            _ if ["server", "not running", "not available"]
                .iter()
                .any(|w| why.contains(w)) =>
            {
                "server_blocked"
            }
            _ if ["simulator", "physical", "device"]
                .iter()
                .any(|w| why.contains(w)) =>
            {
                "device_needed"
            }
            _ if ["build", "release", "preview"]
                .iter()
                .any(|w| why.contains(w)) =>
            {
                "build_needed"
            }
            _ => "skipped_unresolved",
        };
    }
    match result.as_str() {
        "pending" => "pending",
        "human_needed" => "human_uat",
        "issue" => "issue",
        _ => "unknown",
    }
}

/// `audit-uat` as the twin answers it: one result per UAT session with an outstanding item (a test whose result is not
/// `pass`, then each gap: a gap is a truth the test failed, `src/kinds/uat.rs`), its file named by the session's phase
/// directory (`NN-slug`) and name; the totals by category and phase, and by milestone, a session of a milestone that
/// is not complete counting as the current one.
fn twin_audit(p: &crate::harness::Project) -> Value {
    let tests = p.nodes_of("uat_test");
    let gaps = p.nodes_of("uat_gap");
    let mut results = Vec::new();
    for session in p.nodes_of("uat_session") {
        let id = session["id"].as_str().expect("an id");
        let name = id.rsplit('/').next().expect("a name");
        let phase = p.fields_of(session["fields"]["phase"].as_str().expect("a phase"));
        let number = session["fields"]["phase"]
            .as_str()
            .and_then(|ph| ph.rsplit('/').next())
            .expect("a phase number");
        let phase_dir = format!("{number}-{}", phase["slug"].as_str().expect("a slug"));
        let mut items = Vec::new();
        let mut of_session: Vec<&Value> = tests
            .iter()
            .filter(|t| t["fields"]["session"] == id)
            .collect();
        of_session.sort_by_key(|t| t["id"].as_str().unwrap_or_default().to_string());
        let number_of = |test: &str| -> u64 {
            test.rsplit('/')
                .next()
                .and_then(|n| n.trim_start_matches('U').parse().ok())
                .expect("a test number")
        };
        for test in &of_session {
            let f = &test["fields"];
            let result = f["result"].as_str().unwrap_or("pending");
            if result == "pass" {
                continue;
            }
            let mut item = serde_json::json!({
                "test": number_of(test["id"].as_str().expect("an id")),
                "name": test["title"],
                "result": result,
                "category": category(result, f["reason"].as_str(), f["blocked_by"].as_str()),
                "expected": f["expected"],
            });
            for (key, field) in [("reason", "reason"), ("blocked_by", "blocked_by")] {
                if let Some(value) = f.get(field).filter(|v| !v.is_null()) {
                    item[key] = value.clone();
                }
            }
            items.push(item);
        }
        for test in &of_session {
            let test_id = test["id"].as_str().expect("an id");
            for gap in gaps.iter().filter(|g| g["fields"]["test"] == test_id) {
                items.push(serde_json::json!({
                    "name": gap["fields"]["truth"],
                    "result": "failed",
                    "category": category("failed", gap["fields"]["reason"].as_str(), None),
                    "test": number_of(test_id),
                    "reason": gap["fields"]["reason"],
                }));
            }
        }
        if items.is_empty() {
            continue;
        }
        let milestone = phase["milestone"]
            .as_str()
            .expect("a milestone")
            .to_string();
        results.push((
            milestone,
            serde_json::json!({
                "phase": number,
                "phase_dir": phase_dir,
                "file": format!("{name}.md"),
                "file_path": format!(".planning/phases/{phase_dir}/{name}.md"),
                "type": "uat",
                "items": items,
            }),
        ));
    }
    let (mut by_category, mut by_phase) = (serde_json::Map::new(), serde_json::Map::new());
    let (mut current, mut archived) = ((0, 0), (0, 0));
    let mut by_milestone = serde_json::Map::new();
    for (milestone, result) in &results {
        let items = result["items"].as_array().expect("items");
        let complete = p.fields_of(milestone)["state"] == "complete";
        if complete {
            archived = (archived.0 + 1, archived.1 + items.len());
            let n = by_milestone.entry(milestone.clone()).or_insert(0.into());
            *n = (n.as_u64().unwrap_or(0) + items.len() as u64).into();
        } else {
            current = (current.0 + 1, current.1 + items.len());
        }
        let phase = by_phase
            .entry(result["phase"].as_str().expect("a phase").to_string())
            .or_insert(0.into());
        *phase = (phase.as_u64().unwrap_or(0) + items.len() as u64).into();
        for item in items {
            let n = by_category
                .entry(item["category"].as_str().expect("a category").to_string())
                .or_insert(0.into());
            *n = (n.as_u64().unwrap_or(0) + 1).into();
        }
    }
    // `files_scanned`: the reports audit-uat opened, a phase's UAT and VERIFICATION files (a `deferred-items.md` too,
    // which the fixture has none of); the twin holds each as an entity of the milestone.
    let scanned = ["uat_session", "verification"]
        .iter()
        .flat_map(|kind| p.nodes_of(kind))
        .filter(|n| n["id"].as_str().is_some_and(|i| i.starts_with("v1.0/")))
        .count();
    let total_items: usize = results
        .iter()
        .map(|(_, r)| r["items"].as_array().map_or(0, Vec::len))
        .sum();
    serde_json::json!({
        "results": results.iter().map(|(_, r)| r.clone()).collect::<Vec<_>>(),
        "summary": {
            "total_files": results.len(),
            "total_items": total_items,
            "files_scanned": scanned,
            "by_category": by_category,
            "by_phase": by_phase,
            "current_milestone": {"files": current.0, "items": current.1},
            "archived": {"files": archived.0, "items": archived.1, "by_milestone": by_milestone},
        },
    })
}

/// Every field `audit-uat` answers is the twin's answer, but the three named with their reasons.
#[test]
fn the_uat_twin_reports_what_audit_uat_lists() {
    let p = taskboard();
    let mut audit = golden("audit-uat");
    accounted(
        "audit-uat",
        &audit,
        &["results", "summary"],
        &[(
            "acknowledged_files",
            "UAT files gsd-tools skipped for their `audit_acknowledged` marker; a twin session has no such marker: \
             its open gap stays reported until a gap-closure plan resolves it (ACCEPTANCE.md \
             `[uat-acknowledged-marker]`)",
        )],
    );
    accounted(
        "audit-uat summary",
        &audit["summary"],
        &[
            "total_files",
            "total_items",
            "files_scanned",
            "by_category",
            "by_phase",
            "current_milestone",
            "archived",
        ],
        &[(
            "parse_gap_files",
            "a UAT.md whose `### N.` blocks yield no item; the twin's tests are entities the kernel compiled \
             (ACCEPTANCE.md, CLI modules: the markdown readers are not applicable, `parity_roster/modules.rs` \
             DOCUMENT)",
        )],
    );
    let results = audit["results"].as_array_mut().expect("results");
    for result in results.iter_mut() {
        accounted(
            "audit-uat result",
            result,
            &["phase", "phase_dir", "file", "file_path", "type", "items"],
            &[(
                "status",
                "the file's status, which its writer set; the twin's is computed, `partial` while its gap is open \
                 (the_uat_twins_status_is_partial_where_the_file_says_complete)",
            )],
        );
        result.as_object_mut().expect("a result").remove("status");
    }
    audit
        .as_object_mut()
        .expect("audit-uat")
        .remove("acknowledged_files");
    audit["summary"]
        .as_object_mut()
        .expect("summary")
        .remove("parse_gap_files");
    assert_eq!(twin_audit(&p), audit);
}

const UAT_MD: &str = ".planning/phases/01-core/01-UAT.md";
const VERIFICATION_MD: &str = ".planning/phases/01-core/01-VERIFICATION.md";

/// The `key: value` lines of a markdown file's frontmatter (`---` block) or of the block under a `## <heading>`.
fn pairs(text: &str, heading: Option<&str>) -> Vec<(String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let body: Vec<&str> = match heading {
        None => lines
            .iter()
            .skip(1)
            .take_while(|l| **l != "---")
            .copied()
            .collect(),
        Some(h) => lines
            .iter()
            .skip_while(|l| **l != h)
            .skip(1)
            .skip_while(|l| l.is_empty())
            .take_while(|l| !l.is_empty())
            .copied()
            .collect(),
    };
    body.iter()
        .filter_map(|l| l.split_once(": "))
        .map(|(k, v)| (k.to_string(), v.trim().to_string()))
        .collect()
}

fn get(pairs: &[(String, String)], key: &str) -> String {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .unwrap_or_else(|| panic!("{key} is in the file"))
        .1
        .clone()
}

#[test]
fn the_uat_twin_totals_are_the_uat_summary() {
    let p = taskboard();
    // The totals are the `## Summary` block of `01-UAT.md`, parsed: total, passed, issues, pending, skipped, blocked.
    let summary = pairs(&p.read(UAT_MD), Some("## Summary"));
    let expected: serde_json::Map<String, Value> =
        ["total", "passed", "issues", "pending", "skipped", "blocked"]
            .iter()
            .map(|k| {
                (
                    k.to_string(),
                    serde_json::json!(get(&summary, k).parse::<u64>().expect("a count")),
                )
            })
            .collect();
    let mut totals = p.fields_of(SESSION)["totals"].clone();
    // the deferred follow-ups' count is ours: the twin defers none
    assert_eq!(
        totals.as_object_mut().and_then(|t| t.remove("follow_ups")),
        Some(serde_json::json!(0))
    );
    assert_eq!(totals, Value::Object(expected));
    assert_eq!(p.fields_of(&format!("{SESSION}/U2/G1"))["status"], "open");
}

/// A named divergence. `01-UAT.md` and the golden say `complete`, which the file's writer set when the run finished
/// ("testing complete"). The twin's status is computed (`uat-predicate.cts:106-129`): its one issue has a gap that is
/// still open and has no root cause, so the session is `partial`. It becomes `complete` when a gap-closure plan
/// resolves the gap; the twin does not model one.
#[test]
fn the_uat_twins_status_is_partial_where_the_file_says_complete() {
    let p = taskboard();
    let frontmatter = pairs(&p.read(UAT_MD), None);
    assert_eq!(get(&frontmatter, "status"), "complete");
    assert_eq!(golden("audit-uat")["results"][0]["status"], "complete");
    assert_eq!(p.fields_of(SESSION)["status"], "partial");
}

/// `01-VERIFICATION.md` is `passed`, `3/3 must-haves verified` (D-r44-21: the verifier merges the roadmap's success
/// criteria with the plans' must-haves). The twin carries its verifier's verdicts, so it says `passed` and `3/3` with
/// nothing recorded, and the file's three rows pair with the twin's three truths.
#[test]
fn verification_is_three_of_three_on_both_sides() {
    let p = taskboard();
    let file = pairs(&p.read(VERIFICATION_MD), None);
    assert_eq!(get(&file, "status"), "passed");
    assert!(get(&file, "score").starts_with("3/3"), "{file:?}");
    let twin = p.fields_of("v1.0/01/01-VERIFICATION");
    assert_eq!(twin["status"], get(&file, "status"), "{twin}");
    assert_eq!(twin["score"], "3/3", "{twin}");
    // The file's rows, each paired with the twin truth that says it.
    let rows: Vec<String> = gsd_kit::markdown::tables(&p.read(VERIFICATION_MD))
        .into_iter()
        .flat_map(|t| t.rows)
        .filter(|cells| cells.iter().any(|c| c.contains("VERIFIED")))
        .map(|cells| cells.get(1).cloned().unwrap_or_default())
        .collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    let truths = p.nodes_of("truth");
    let phase_one: Vec<String> = truths
        .iter()
        .filter(|n| n["id"].as_str().is_some_and(|i| i.starts_with("v1.0/01/")))
        .map(|n| {
            n["fields"]["text"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
        })
        .collect();
    assert_eq!(phase_one.len(), 3, "{phase_one:?}");
    let pairing = [
        ("add a task with a title", "next integer id"),
        ("mark a task complete by its id", "completed by its id"),
        ("does not exist fails", "does not exist fails"),
    ];
    for (row, (said, twin_says)) in rows.iter().zip(pairing) {
        assert!(row.contains(said), "{row} says {said}");
        assert!(
            phase_one.iter().any(|t| t.contains(twin_says)),
            "{twin_says} in {phase_one:?}"
        );
    }
    // Stripped of its verdicts the verification is pending.
    let q = taskboard();
    q.strip_verdicts();
    let before = q.fields_of("v1.0/01/01-VERIFICATION");
    assert_eq!(
        (before["status"].clone(), before["score"].clone()),
        ("pending".into(), "0/3".into())
    );
}

/// P7 (D-r44-21): the verifier's seven verdicts on phase 01 are committed into the twin's `spec/` and its harness
/// ledger, and they are fresh in any copy of it, before and after a collect of its tests. `GSD_BLESS=1` records them
/// on a stripped copy over the collected thread and writes the files back, the ledger without its `facts:` lines: the
/// fact store is not committed.
#[test]
fn the_twin_holds_its_verifier_verdicts() {
    if std::env::var_os("GSD_BLESS").is_some() {
        let p = taskboard();
        p.strip_verdicts();
        let collect = p.collect_node_test_golden();
        assert_eq!(collect.code, 0, "{}", collect.all());
        let recorded = p.verify_phase("v1.0/01");
        assert_eq!(
            recorded, 7,
            "phase 01's three truths, two artifacts and two key links"
        );
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../parity/fixtures/taskboard");
        let files: Vec<String> = std::fs::read_dir(fixture.join("spec"))
            .expect("the spec dir")
            .map(|e| {
                format!(
                    "spec/{}",
                    e.expect("an entry").file_name().to_string_lossy()
                )
            })
            .collect();
        for file in files {
            std::fs::write(fixture.join(&file), p.read(&file)).expect("the fixture file");
        }
        let ledger = p.read("specforge-harness");
        let kept: Vec<&str> = ledger
            .lines()
            .filter(|l| {
                l.split(' ')
                    .nth(1)
                    .is_none_or(|key| !key.starts_with("facts:"))
            })
            .collect();
        std::fs::write(
            fixture.join("specforge-harness"),
            format!("{}\n", kept.join("\n")),
        )
        .expect("the fixture's ledger");
        eprintln!("recorded {recorded} verdicts into the twin");
    }
    let fresh = taskboard();
    assert_eq!(
        fresh.verify_phase("v1.0/01"),
        0,
        "no E501 judgement is pending in phase 01: GSD_BLESS=1 records them"
    );
    let collected = taskboard();
    let collect = collected.collect_node_test_golden();
    assert_eq!(collect.code, 0, "{}", collect.all());
    assert_eq!(
        collected.verify_phase("v1.0/01"),
        0,
        "the verdicts are fresh over the collected thread too"
    );
}
