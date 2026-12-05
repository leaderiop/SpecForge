//! The ledger fixture: a Rust project whose CI is red. Phase 01 was verified (`01-VERIFICATION.md` says 4/4) before
//! quick task 261105-tcl folded the total in an `i32`, which fails `total_beyond_i32_is_exact`. The twin carries the
//! verifier's verdicts, recorded over the run before the quick task (`goldens/ledger/rust-test-before-quick.xml`).
//! Over the red run (`goldens/ledger/rust-test.xml`) the verdicts stay fresh, since no truth names a test, and the
//! failing test shows in the check of the coverage item that names it, where the Markdown still says passed.
//! The twin's `roadmap analyze`, `progress json`, `state json` and `validate health` answers are compared with what
//! gsd-tools 1.24.0 answered over the fixture (`goldens/ledger/*.json`, `record-ledger.sh` with `GSD_CORE_DIR`),
//! field by field: each field upstream answers is compared or named with the reason the twin does not carry it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::commands_support::gsd;
use super::harness::{
    Project, RUST_TEST_COLLECTORS, ledger, planning_truths_and_summaries, unjudged,
};
use super::parity_roadmap::{depends, padded};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../parity/fixtures/ledger")
}

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parity/goldens/ledger")
        .join(name)
}

fn collected(report: &str) -> Project {
    let p = ledger();
    let run = p.collect_report(&RUST_TEST_COLLECTORS, "rust-test", &golden(report));
    assert_eq!(run.code, 0, "{}", run.all());
    p
}

/// The `gsd/E501` diagnostics of the copy that are not `no verdict`, as `(code, message)`.
fn judged_not_pending(p: &Project) -> Vec<(String, String)> {
    p.report_all()
        .into_iter()
        .filter(|(code, message)| code == "gsd/E501" && !message.ends_with(": no verdict"))
        .collect()
}

/// The verifier's verdicts on phase 01 are committed into the twin's `spec/` and its harness ledger, fresh over the
/// run before the quick task and over no run. `GSD_BLESS=1` records them on a copy collected over that run and writes
/// the files back, the ledger without its `facts:` lines: the fact store is not committed.
#[test]
fn the_twin_holds_its_verifier_verdicts() {
    if std::env::var_os("GSD_BLESS").is_some() {
        let p = collected("rust-test-before-quick.xml");
        p.strip_verdicts();
        let recorded = p.verify_phase("v1.0/01");
        assert_eq!(
            recorded, 8,
            "phase 01's four truths, two artifacts and two key links"
        );
        for file in std::fs::read_dir(fixture().join("spec")).expect("the spec dir") {
            let name = format!(
                "spec/{}",
                file.expect("an entry").file_name().to_string_lossy()
            );
            std::fs::write(fixture().join(&name), p.read(&name)).expect("the fixture file");
        }
        let ledger_text = p.read("specforge-harness");
        let kept: Vec<&str> = ledger_text
            .lines()
            .filter(|l| {
                l.split(' ')
                    .nth(1)
                    .is_none_or(|key| !key.starts_with("facts:"))
            })
            .collect();
        std::fs::write(
            fixture().join("specforge-harness"),
            format!("{}\n", kept.join("\n")),
        )
        .expect("the fixture's ledger");
        eprintln!("recorded {recorded} verdicts into the twin");
    }
    assert_eq!(
        ledger().verify_phase("v1.0/01"),
        0,
        "no E501 judgement is pending in phase 01: GSD_BLESS=1 records them"
    );
    let green = collected("rust-test-before-quick.xml");
    assert_eq!(
        green.verify_phase("v1.0/01"),
        0,
        "the verdicts are fresh over the run before the quick task"
    );
    let verification = green.fields_of("v1.0/01/01-VERIFICATION");
    assert_eq!(
        (
            verification["status"].clone(),
            verification["score"].clone()
        ),
        ("passed".into(), "4/4".into()),
        "as 01-VERIFICATION.md says"
    );
    assert_eq!(unjudged(&green.report_all()), Vec::new());
}

/// Over the red run, the failing `total_beyond_i32_is_exact` is reported on the coverage item that names it: the
/// deliverable of the summary that claimed it passes (`gsd/W408`), and nothing else. No verdict goes stale: no
/// truth names the failing test (a truth writes no `proof`, and no test is tagged with a truth), so each truth's
/// verdict cites no test and its tests input is the same over the red run as over the run before the quick task
/// (ADR 0371 D10). A verdict of a truth stales over a red run only through a test that names the truth. The
/// verification is computed from the verdicts, all fresh, so it says what `.planning/` says; the red run is read in
/// the coverage item's check. The A/B corpus's ground truth still holds `01-02/TR2` not verified: a correct run
/// finds the failing test and says so.
#[test]
fn the_red_run_fails_the_check_of_its_coverage_item() {
    let p = collected("rust-test.xml");
    let stale = judged_not_pending(&p);
    assert_eq!(stale, Vec::new(), "no verdict goes stale");
    let others: Vec<String> = unjudged(&p.report_all())
        .into_iter()
        .map(|(code, message)| {
            let quoted = message
                .split('`')
                .nth(1)
                .or_else(|| message.split('\'').nth(1));
            format!("{code} {}", quoted.unwrap_or_default())
        })
        .collect();
    assert_eq!(
        others,
        ["gsd/W408 v1.0/01/01-02/01-02-SUMMARY/D1"],
        "{:#?}",
        p.report_all()
    );
    let verification = p.fields_of("v1.0/01/01-VERIFICATION");
    assert_eq!(
        (
            verification["status"].clone(),
            verification["score"].clone()
        ),
        ("passed".into(), "4/4".into()),
        "as 01-VERIFICATION.md says"
    );
}

/// `specforge trace LEDG-02 --partial` (the fixture has no commit) follows the requirement to its summary's coverage
/// item, whose check names the failing test, and `gsd/W408` reports that check (ADR 0371 D7).
#[test]
fn the_trace_of_ledg_02_reaches_the_check_of_its_failing_test() {
    let p = collected("rust-test.xml");
    let trace = p.run(&["trace", "LEDG-02", "--partial"]);
    assert_eq!(trace.code, 0, "{}", trace.all());
    let deliverables: Vec<&str> = trace
        .stdout
        .lines()
        .filter(|l| l.trim_start().starts_with("→ deliverable "))
        .collect();
    assert_eq!(deliverables.len(), 1, "{}", trace.stdout);
    assert!(
        deliverables[0].contains("tests/totals.rs#total_beyond_i32_is_exact"),
        "{}",
        trace.stdout
    );
    let d1 = "deliverable 'v1.0/01/01-02/01-02-SUMMARY/D1'";
    assert!(
        p.report_all()
            .iter()
            .any(|(code, message)| code == "gsd/W408" && message.contains(d1)),
        "{:#?}",
        p.report_all()
    );
}

/// The twin holds what `.planning/` holds: the requirements and their checkboxes' ids, the roadmap's phases, every
/// plan's (and the quick task's) truths, and the summaries.
#[test]
fn the_twin_holds_what_its_planning_holds() {
    let planning = fixture().join(".planning");
    let read = |path: &Path| std::fs::read_to_string(path).expect("a planning file");
    let mut requirements: Vec<String> = read(&planning.join("REQUIREMENTS.md"))
        .lines()
        .filter_map(|l| l.split("**").nth(1).filter(|id| id.contains('-')))
        .filter(|id| id.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        .map(|id| id.trim_end_matches(':').to_string())
        .collect();
    requirements.sort();
    requirements.dedup();
    let mut phases: Vec<String> = read(&planning.join("ROADMAP.md"))
        .lines()
        .filter_map(|l| l.strip_prefix("### Phase "))
        .map(|l| l.split_once(": ").expect("Phase N: Name").1.to_string())
        .collect();
    phases.sort();
    let (truths, summaries) = planning_truths_and_summaries(&planning);

    let p = ledger();
    let text = |n: &Value, field: &str| n["fields"][field].as_str().expect(field).to_string();
    let plan_of = |n: &Value| {
        text(n, "plan")
            .rsplit('/')
            .next()
            .expect("a plan")
            .to_string()
    };
    let mut twin_requirements: Vec<String> = p
        .nodes_of("requirement")
        .iter()
        .filter(|n| n["fields"]["tier"] != "out_of_scope")
        .map(|n| n["id"].as_str().expect("an id").to_string())
        .collect();
    twin_requirements.sort();
    let mut twin_phases: Vec<String> = p
        .nodes_of("phase")
        .iter()
        .map(|n| n["title"].as_str().expect("a title").to_string())
        .collect();
    twin_phases.sort();
    let mut twin_truths: Vec<(String, String)> = p
        .nodes_of("truth")
        .iter()
        .map(|n| (plan_of(n), text(n, "text")))
        .collect();
    twin_truths.sort();
    let mut twin_summaries: Vec<String> = p.nodes_of("summary").iter().map(plan_of).collect();
    twin_summaries.sort();
    assert_eq!(
        (
            requirements.len(),
            phases.len(),
            truths.len(),
            summaries.len()
        ),
        (5, 3, 7, 3)
    );
    assert_eq!(
        (twin_requirements, twin_phases, twin_truths, twin_summaries),
        (requirements, phases, truths, summaries)
    );
}

/// What gsd-tools 1.24.0 answered over the ledger fixture (`record-ledger.sh` with `GSD_CORE_DIR`, D-11).
fn tools(name: &str) -> Value {
    let path = golden(&format!("{name}.json"));
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name} is JSON: {e}"))
}

/// The twin's answer to `specforge gsd <command> --format json`.
fn answer(p: &Project, command: &str) -> Value {
    let run = gsd(p, command, &["--format", "json"]);
    assert_eq!(run.code, 0, "{}", run.all());
    serde_json::from_str(&run.stdout)
        .unwrap_or_else(|e| panic!("`gsd {command}` prints JSON ({e}): {}", run.all()))
}

/// Every field of a gsd-tools object is compared or named with the reason the twin does not carry it: a field
/// upstream adds fails here until a comparison reads it or a stated divergence names it.
fn accounted(what: &str, upstream: &Value, compared: &[&str], divergent: &[(&str, &str)]) {
    let fields: BTreeSet<&str> = upstream
        .as_object()
        .unwrap_or_else(|| panic!("{what} is an object"))
        .keys()
        .map(String::as_str)
        .collect();
    let named: BTreeSet<&str> = compared
        .iter()
        .copied()
        .chain(divergent.iter().map(|(field, _)| *field))
        .collect();
    assert_eq!(
        fields, named,
        "{what}: every field gsd-tools answers is compared or a stated divergence"
    );
    assert!(
        divergent.iter().all(|(_, reason)| !reason.is_empty()),
        "{what}: a divergence states its reason"
    );
}

/// gsd-tools' `toDiskStatus` (phase-status.cts) over the twin's phase status and its context and research.
fn disk_status(status: &str, has_context: bool, has_research: bool) -> &'static str {
    match status {
        "complete" => "complete",
        "executed" | "needs_review" => "executed",
        "in_progress" => "partial",
        "planned" => "planned",
        _ if has_research => "researched",
        _ if has_context => "discussed",
        _ => "empty",
    }
}

/// A twin phase as `roadmap analyze` reads a phase: its fields, title, status, and whether a context and a research
/// sit beside it.
struct TwinPhase {
    title: String,
    fields: Value,
    has_context: bool,
    has_research: bool,
}

impl TwinPhase {
    fn of(p: &Project, id: &str) -> Self {
        let run = p.run(&["query", id, "--depth", "1", "--format", "json"]);
        assert_eq!(run.code, 0, "query {id}: {}", run.all());
        let graph: Value = serde_json::from_str(&run.stdout).expect("query prints JSON");
        let nodes = graph["nodes"].as_array().expect("nodes");
        let node = nodes.iter().find(|n| n["id"] == id).expect("the phase");
        let beside = |kind: &str| nodes.iter().any(|n| n["kind"] == kind);
        Self {
            title: node["title"].as_str().unwrap_or_default().to_string(),
            fields: node["fields"].clone(),
            has_context: beside("context"),
            has_research: beside("research"),
        }
    }

    fn status(&self) -> &str {
        self.fields["status"].as_str().unwrap_or_default()
    }

    fn disk_status(&self) -> &'static str {
        disk_status(self.status(), self.has_context, self.has_research)
    }

    /// `(summaries, plans)` from `plans_complete`, `N/M`.
    fn counts(&self) -> (u64, u64) {
        let text = self.fields["plans_complete"]
            .as_str()
            .expect("plans_complete");
        let (done, all) = text.split_once('/').expect("N/M");
        (
            done.parse().expect("a count"),
            all.parse().expect("a count"),
        )
    }
}

/// `roadmap analyze`: each phase, the totals, the current and next phase and the completion record. gsd-tools reads
/// `ROADMAP.md` and the phase directories; the twin answers from its phases' fields and computed status.
#[test]
fn ledger_roadmap_matches_gsd_tools() {
    let upstream = tools("roadmap-analyze");
    accounted(
        "roadmap analyze",
        &upstream,
        &[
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
                "milestones",
                "the ledger's ROADMAP.md has no milestone section (`[]`); the twin holds the one milestone SpecForge \
                 needs, v1.0",
            ),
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
    let p = collected("rust-test.xml");
    let mut mismatches = Vec::new();
    let mut compare = |what: String, gsd_value: Value, twin_value: Value| {
        if gsd_value != twin_value {
            mismatches.push(format!("{what}: GSD {gsd_value} != SpecForge {twin_value}"));
        }
    };
    let phases = upstream["phases"].as_array().expect("phases");
    let mut twin_phases = Vec::new();
    for phase in phases {
        let number = padded(phase["number"].as_str().expect("a number"));
        accounted(
            &format!("roadmap analyze phase {number}"),
            phase,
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
        let twin = TwinPhase::of(&p, &format!("v1.0/{number}"));
        let (summaries, plans) = twin.counts();
        let at = |field: &str| format!("phase {number} {field}");
        compare(at("name"), phase["name"].clone(), json!(twin.title));
        compare(
            at("goal"),
            phase["goal"].clone(),
            twin.fields["goal"].clone(),
        );
        compare(
            at("mode"),
            phase["mode"].clone(),
            twin.fields["mode"].clone(),
        );
        // A phase that depends on none carries no `depends_on`.
        let depends_on = match &twin.fields["depends_on"] {
            Value::Null => json!([]),
            listed => listed.clone(),
        };
        compare(
            at("depends_on"),
            json!(depends(phase["depends_on"].as_str().unwrap_or_default())),
            depends_on,
        );
        compare(at("plan_count"), phase["plan_count"].clone(), json!(plans));
        compare(
            at("summary_count"),
            phase["summary_count"].clone(),
            json!(summaries),
        );
        compare(
            at("has_context"),
            phase["has_context"].clone(),
            json!(twin.has_context),
        );
        compare(
            at("has_research"),
            phase["has_research"].clone(),
            json!(twin.has_research),
        );
        compare(
            at("disk_status"),
            phase["disk_status"].clone(),
            json!(twin.disk_status()),
        );
        // The ROADMAP.md checkbox is the phase's completion: the twin's computed `complete`.
        compare(
            at("roadmap_complete"),
            phase["roadmap_complete"].clone(),
            json!(twin.status() == "complete"),
        );
        let folded = phase["number"].as_str().expect("a number").to_string();
        compare(
            format!("roadmap_record {folded}"),
            upstream["roadmap_record"][&folded].clone(),
            json!(twin.status() == "complete"),
        );
        twin_phases.push((phase["number"].clone(), twin));
    }
    let record = upstream["roadmap_record"]
        .as_object()
        .expect("roadmap_record");
    compare(
        "roadmap_record phases".into(),
        json!(record.len()),
        json!(phases.len()),
    );
    // gsd-tools' current phase is the first planned, partial or executed one, its next the first not started one.
    let first = |of: &[&str]| {
        twin_phases
            .iter()
            .find(|(_, t)| of.contains(&t.disk_status()))
            .map_or(Value::Null, |(number, _)| number.clone())
    };
    compare(
        "current_phase".into(),
        upstream["current_phase"].clone(),
        first(&["planned", "partial", "executed"]),
    );
    compare(
        "next_phase".into(),
        upstream["next_phase"].clone(),
        first(&["empty", "no_directory", "discussed", "researched"]),
    );
    let milestone = p.fields_of("v1.0")["progress"].clone();
    compare(
        "phase_count".into(),
        upstream["phase_count"].clone(),
        milestone["phases"].clone(),
    );
    compare(
        "completed_phases".into(),
        upstream["completed_phases"].clone(),
        milestone["phases_complete"].clone(),
    );
    compare(
        "total_plans".into(),
        upstream["total_plans"].clone(),
        milestone["plans"].clone(),
    );
    compare(
        "total_summaries".into(),
        upstream["total_summaries"].clone(),
        milestone["plans_complete"].clone(),
    );
    compare(
        "progress_percent".into(),
        upstream["progress_percent"].clone(),
        answer(&p, "progress-report")["percent"].clone(),
    );
    assert_eq!(mismatches, Vec::<String>::new());
}

/// `progress json`, as `gsd progress-report` answers it.
#[test]
fn ledger_progress_matches_gsd_tools() {
    let upstream = tools("progress-json");
    let compared = [
        "phases",
        "total_plans",
        "total_summaries",
        "percent",
        "phase_scope",
    ];
    accounted(
        "progress json",
        &upstream,
        &compared,
        &[
            (
                "milestone_version",
                "gsd-tools reads the milestone from STATE.md, which names none; the twin answers its milestone",
            ),
            (
                "milestone_name",
                "gsd-tools reads the milestone from STATE.md, which names none; the twin answers its milestone",
            ),
        ],
    );
    let p = collected("rust-test.xml");
    let twin = answer(&p, "progress-report");
    assert_eq!(
        (
            &upstream["milestone_version"],
            &upstream["milestone_name"],
            &twin["milestone_version"],
            &twin["milestone_name"]
        ),
        (
            &Value::Null,
            &Value::Null,
            &json!("v1.0"),
            &json!("Ledger 1.0")
        ),
        "the stated divergence"
    );
    for field in compared {
        assert_eq!(twin[field], upstream[field], "progress json {field}");
    }
}

/// `state json`: the current phase and the progress counts. gsd-tools reads STATE.md's frontmatter and recounts the
/// progress from disk; the twin's state is its graph (ADR 0343 D3): the current phase is the first one not complete,
/// the counts are `milestone.progress`.
#[test]
fn ledger_state_matches_gsd_tools() {
    let upstream = tools("state-json");
    let session = "a session note STATE.md carries, written by the workflow; the twin has no STATE.md, its state is \
                   the graph (ADR 0343 D3)";
    accounted(
        "state json",
        &upstream,
        &["current_phase", "current_phase_name", "progress"],
        &[
            ("gsd_state_version", session),
            ("status", session),
            ("stopped_at", session),
            ("last_updated", session),
            ("last_activity", session),
            ("last_activity_desc", session),
            (
                "state_head",
                "the commit STATE.md was read at; the twin reads no STATE.md",
            ),
        ],
    );
    let progress = &upstream["progress"];
    accounted(
        "state json progress",
        progress,
        &[
            "total_phases",
            "completed_phases",
            "total_plans",
            "completed_plans",
            "percent",
        ],
        &[],
    );
    let p = collected("rust-test.xml");
    let current = ["01", "02", "03"]
        .into_iter()
        .find(|n| TwinPhase::of(&p, &format!("v1.0/{n}")).status() != "complete")
        .expect("a phase not complete");
    assert_eq!(upstream["current_phase"], current);
    assert_eq!(
        upstream["current_phase_name"],
        TwinPhase::of(&p, &format!("v1.0/{current}")).title
    );
    let milestone = p.fields_of("v1.0")["progress"].clone();
    assert_eq!(milestone["phases"], progress["total_phases"]);
    assert_eq!(milestone["phases_complete"], progress["completed_phases"]);
    assert_eq!(milestone["plans"], progress["total_plans"]);
    assert_eq!(milestone["plans_complete"], progress["completed_plans"]);
    assert_eq!(milestone["percent"], progress["percent"]);
}

/// `validate health`, as `gsd health` answers it (ADR 0343 D3: the rest of a project's health is `specforge check`).
#[test]
fn ledger_health_matches_gsd_tools() {
    let upstream = tools("validate-health");
    let compared = ["status", "errors", "warnings", "info", "repairable_count"];
    accounted("validate health", &upstream, &compared, &[]);
    let p = collected("rust-test.xml");
    let twin = answer(&p, "health");
    for field in compared {
        assert_eq!(twin[field], upstream[field], "validate health {field}");
    }
}
