//! The vault twin answers as gsd-tools did over the vault fixture: hooks, threat IDs, the ship gate, the
//! audit trail and the settings, each compared with the golden `record-security.sh` recorded on gsd-core
//! 1.24.0 (`gsd/parity/goldens/vault/`). A known difference is normalised here and
//! listed in ACCEPTANCE.

use std::process::Command;

use serde_json::{Value, json};

use super::accounted::accounted;
use super::harness::{
    Project, is_judged, judged, planning_truths_and_summaries, taskboard, unjudged, vault,
};
use gsd_security::commands::hooks::{ARTIFACTS, FRAGMENT};

fn project() -> Project {
    vault().with_extension("@gsd/security", "GSD_SECURITY_WASM")
}

fn golden(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parity/goldens/vault")
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json_of(run: &super::harness::Run) -> Value {
    assert_eq!(run.code, 0, "{}", run.all());
    serde_json::from_str(&run.stdout).unwrap_or_else(|e| panic!("JSON ({e}): {}", run.all()))
}

fn gsd(p: &Project, args: &[&str]) -> Value {
    let mut all = vec!["gsd"];
    all.extend_from_slice(args);
    all.extend_from_slice(&["--format", "json"]);
    json_of(&p.run(&all))
}

const POINT: &str = "the loop point the call names; `security_hooks` takes it as its argument, and echoing it back is \
                     the loop host's contract (ACCEPTANCE.md, CLI modules: `loop-*` is not applicable, \
                     `parity_roster/modules.rs`)";
const RENDERED: &str = "the hooks as Markdown for gsd-tools' loop host to paste into a workflow; core's prompts read \
                        `activeHooks` as JSON (`SHIP_PRE_HOOKS_JSON`), and the loop host is not applicable \
                        (ACCEPTANCE.md, CLI modules: `loop-*`, `parity_roster/modules.rs`)";

/// Where each other capability of a `render-hooks` golden lands (`gsd/README.md`, "GSD capabilities, one by one"):
/// `@gsd/security` answers only the security capability's hooks, and core asks every loaded capability extension the
/// same question (ADR gsd/0002).
const OTHER_CAPABILITIES: [(&str, &str); 6] = [
    ("ai-integration", "`@gsd/ai`"),
    ("ui", "`@gsd/ui`"),
    ("drift", "`@gsd/codebase`"),
    (
        "pattern-mapper",
        "`@gsd/core` settings and rules, not a hook",
    ),
    (
        "assumption-delta",
        "`@gsd/core` settings and rules, not a hook",
    ),
    ("schema-gate", "`@gsd/core` settings and rules, not a hook"),
];

/// Every field of a `render-hooks` golden is compared or named: `activeHooks` by its security entries, each other
/// entry being the hook of a capability that lands elsewhere ([`OTHER_CAPABILITIES`]).
fn render_hooks_accounted(name: &str, golden: &Value) {
    accounted(
        name,
        golden,
        &["activeHooks"],
        &[("point", POINT), ("rendered", RENDERED)],
    );
    for hook in golden["activeHooks"].as_array().expect("activeHooks") {
        let cap = hook["capId"].as_str().expect("a capId");
        assert!(
            cap == "security"
                || OTHER_CAPABILITIES
                    .iter()
                    .any(|(other, lands)| *other == cap && !lands.is_empty()),
            "{name}: the hook of {cap}, which lands nowhere named"
        );
    }
}

/// The entries of a golden's `activeHooks` that are the security capability's.
fn security_entries(golden: &Value) -> Value {
    Value::Array(
        golden["activeHooks"]
            .as_array()
            .expect("activeHooks")
            .iter()
            .filter(|h| h["capId"] == "security")
            .cloned()
            .collect(),
    )
}

#[test]
fn the_hooks_are_the_security_entries_of_render_hooks() {
    let p = project();
    for (point, name) in [
        ("plan:pre", "render-hooks-plan-pre"),
        ("verify:post", "render-hooks-verify-post"),
        ("ship:pre", "render-hooks-ship-pre"),
    ] {
        render_hooks_accounted(name, &golden(name));
        let mut theirs = security_entries(&golden(name));
        assert_eq!(theirs.as_array().map(Vec::len), Some(1), "{name}");
        // [fragment-repointed]: the plan's threat model is entities here, not a `<threat_model>` block
        if let Some(inline) = theirs[0]["fragment"]["inline"].as_str() {
            assert!(inline.contains("<threat_model>"), "{inline}");
            theirs[0]["fragment"]["inline"] = FRAGMENT.into();
        }
        // [verify-post-produces]: the step names kinds here, not upstream's files
        for (key, file, kind) in ARTIFACTS {
            if theirs[0][key] == json!([file]) {
                theirs[0][key] = json!([kind]);
            }
        }
        let ours = gsd(&p, &["security-hooks", point]);
        assert_eq!(ours["activeHooks"], theirs, "{point}");
        // upstream omits skippedHooks without --after-fingerprint; ours prints the empty list
        assert_eq!(ours["skippedHooks"], json!([]), "{point}");
    }
}

#[test]
fn with_enforcement_off_no_security_hook_is_active() {
    let p = project();
    p.settings_of(
        "@gsd/security",
        json!({"workflow.security_enforcement": false}),
    );
    for (point, name) in [
        ("plan:pre", "render-hooks-plan-pre-off"),
        ("verify:post", "render-hooks-verify-post-off"),
        ("ship:pre", "render-hooks-ship-pre-off"),
    ] {
        render_hooks_accounted(name, &golden(name));
        assert_eq!(security_entries(&golden(name)), json!([]), "{name}");
        assert_eq!(
            gsd(&p, &["security-hooks", point])["activeHooks"],
            json!([]),
            "{point}"
        );
    }
}

#[test]
fn the_settings_are_the_four_config_gets() {
    let p = project();
    let run = p.run(&[
        "settings",
        "--extension",
        "@gsd/security",
        "--format",
        "json",
    ]);
    assert_eq!(run.code, 0, "{}", run.all());
    let listed: Value = serde_json::from_str(&run.stdout).expect("JSON");
    let items = listed["extensions"][0]["settings"]
        .as_array()
        .expect("settings");
    for (key, name) in [
        (
            "workflow.security_enforcement",
            "config-get-security-enforcement",
        ),
        (
            "workflow.security_asvs_level",
            "config-get-security-asvs-level",
        ),
        ("workflow.security_block_on", "config-get-security-block-on"),
        (
            "security.injection_blocking",
            "config-get-injection-blocking",
        ),
    ] {
        let item = items
            .iter()
            .find(|i| i["name"] == key)
            .unwrap_or_else(|| panic!("{key}: {listed}"));
        let value = &item["value"];
        assert_eq!(value, &golden(name), "{key}");
    }
}

/// The ids upstream names a plan by: `01-01-PLAN.md`.
fn as_upstream(duplicates: &Value) -> Value {
    Value::Array(
        duplicates
            .as_array()
            .expect("duplicates")
            .iter()
            .map(|d| {
                let plans: Vec<String> = d["plans"]
                    .as_array()
                    .expect("plans")
                    .iter()
                    .map(|p| format!("{}-PLAN.md", p.as_str().expect("a plan")))
                    .collect();
                json!({"id": d["id"], "plans": plans})
            })
            .collect(),
    )
}

#[test]
fn the_threat_ids_are_the_init_fields() {
    let p = project();
    for (phase, name) in [
        ("01", "init-execute-phase-1"),
        ("02", "init-execute-phase-2"),
    ] {
        let theirs = golden(name);
        let ours = gsd(&p, &["threat-ids", phase]);
        assert_eq!(
            as_upstream(&ours["threat_id_duplicates"]),
            theirs["threat_id_duplicates"],
            "{phase}"
        );
        assert_eq!(
            ours["threat_id_duplicate_count"], theirs["threat_id_duplicate_count"],
            "{phase}"
        );
    }
    // plan-phase answers the same fields for phase 1
    let plan = golden("init-plan-phase-1");
    assert_eq!(
        plan["threat_id_duplicates"],
        golden("init-execute-phase-1")["threat_id_duplicates"]
    );
}

#[test]
fn the_ship_gate_blocks_as_check_predicate_did() {
    let p = project();
    // The predicate the gate evaluates is the ship:pre hook's: its kind and the value it expects.
    let predicate =
        gsd(&p, &["security-hooks", "ship:pre"])["activeHooks"][0]["check"]["predicate"].clone();
    let message = "the sentence gsd-tools' predicate engine prints; the twin's gate says its verdict in its own \
                   message, and the facts the sentence holds (the field, the artifact, the value found and the one \
                   expected) are compared (ACCEPTANCE.md `[verdict-sentences]`)";
    // phase 1: an audit with one blocking threat open; upstream read `threats_open: 1` from its frontmatter
    let theirs = golden("check-predicate-1");
    accounted(
        "check-predicate-1",
        &theirs,
        &["block", "details"],
        &[("message", message)],
    );
    accounted(
        "check-predicate-1 details",
        &theirs["details"],
        &["kind", "match", "actual", "expected"],
        &[],
    );
    let ours = gsd(&p, &["security-gate", "01"]);
    assert_eq!(ours["block"], theirs["block"]);
    assert_eq!(theirs["details"]["kind"], predicate["kind"]);
    assert_eq!(theirs["details"]["expected"], predicate["equals"]);
    assert_eq!(
        ours["details"]["threats_open"].to_string(),
        theirs["details"]["actual"].as_str().expect("actual")
    );
    assert_eq!(
        theirs["details"]["match"],
        ours["details"]["threats_open"] == predicate["equals"]
    );
    assert_eq!(ours["details"]["code"], "SECURITY_SHIP_GATE_OPEN_THREATS");
    // phase 2: no audit; upstream found no SECURITY.md
    let theirs = golden("check-predicate-2");
    accounted(
        "check-predicate-2",
        &theirs,
        &["block", "details"],
        &[("message", message)],
    );
    accounted(
        "check-predicate-2 details",
        &theirs["details"],
        &["kind", "artifactNotFound"],
        &[],
    );
    let ours = gsd(&p, &["security-gate", "02"]);
    assert_eq!(ours["block"], theirs["block"]);
    assert_eq!(theirs["details"]["kind"], predicate["kind"]);
    assert_eq!(
        theirs["details"]["artifactNotFound"],
        ours["details"]["exists"] == false
    );
    assert_eq!(ours["details"]["code"], "SECURITY_SHIP_GATE_NO_REVIEW");
}

#[test]
fn the_audit_trail_appends_once_per_change_as_append_audit_did() {
    let p = project();
    // the fixture's trail ends at (3 found, 1 closed, 2 open); this verdict closes more. It names no duplicate ID but
    // `T-01-SC`, which both plans keep by design (that case was once avoided here)
    let verdict = json!({"threats": [
        {"id": "T-01-01", "status": "closed", "evidence": "src/vault.js:20"},
        {"id": "T-01-03", "status": "closed"},
        {"id": "T-01-SC", "status": "closed"},
    ]});
    let record = || {
        let run = p.run(&[
            "gsd",
            "record-security-audit",
            "01",
            "--verdict",
            &verdict.to_string(),
            "--format",
            "json",
        ]);
        json_of(&run)["output"]["appended"].clone()
    };
    // the counts differ from upstream's rows (the twin also holds the supply-chain rows and the duplicate), the
    // decision to append does not
    for name in ["append-audit-1", "append-audit-2"] {
        accounted(name, &golden(name), &["appended"], &[]);
    }
    assert_eq!(record(), golden("append-audit-1")["appended"]);
    assert_eq!(record(), golden("append-audit-2")["appended"]);
}

/// The `SHIP_PRE_HOOKS_JSON` line of core's rendered `ship` prompt, run in bash, gives the security gate.
#[test]
fn the_ship_prompts_hook_line_gives_the_security_gate() {
    if Command::new("bash").arg("--version").output().is_err() {
        eprintln!("skipped: bash is absent");
        return;
    }
    // the vault's phase 1 is not verified, so `ship` refuses it (E511); the hook line reads only settings, so the
    // prompt is rendered and the line run on the verified taskboard twin
    let p = taskboard().with_extension("@gsd/security", "GSD_SECURITY_WASM");
    assert_eq!(p.verify_phase("v1.0/01"), 0);
    let rendered = p.run(&[
        "prompt",
        "gsd.ship",
        "--host",
        "claude-code",
        "--format",
        "json",
        "--",
        "v1.0/01",
    ]);
    let text = json_of(&rendered)["messages"][0]["text"]
        .as_str()
        .expect("text")
        .to_string();
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("SHIP_PRE_HOOKS_JSON="))
        .expect("the ship:pre line");
    let bin = tempfile::tempdir().expect("a bin dir");
    std::os::unix::fs::symlink(
        crate::harness::specforge_bin(),
        bin.path().join("specforge"),
    )
    .expect("a link");
    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("bash")
        .current_dir(p.root())
        .env("PATH", path)
        .env("SPECFORGE_WASMTIME_CACHE", super::harness::compile_cache())
        .args(["-c", &format!("{line}\necho \"$SHIP_PRE_HOOKS_JSON\"")])
        .output()
        .expect("bash runs");
    let got: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    assert_eq!(
        got["activeHooks"],
        security_entries(&golden("render-hooks-ship-pre"))
    );
}

/// The fixture's spec twin checks with both extensions loaded: its one error is the duplicate threat ID the fixture
/// exists to carry (`T-01-02` in both plans of phase 1, reported once per claim), and every field and enum it writes is
/// `@gsd/security`'s own (an unknown one would be an `E0xx`). Besides it, the judged rules say `no verdict` on exactly
/// the entities they target: no verifier has run on the twin, as none has on `.planning/` (no `VERIFICATION.md`).
/// Its harness-written fields (a threat's `status` and `evidence`, the audit run's counts) are vouched for by the
/// fixture's `specforge-harness` ledger, as the taskboard's verdicts are; without a line there, `E083`.
#[test]
fn the_twin_checks_but_for_the_duplicate_threat_id() {
    let p = project();
    let report = p.report_all();
    assert_eq!(judged(&report), p.expected_judged(&[]), "{report:#?}");
    assert!(
        report
            .iter()
            .filter(|(code, _)| is_judged(code))
            .all(|(_, message)| message.ends_with(": no verdict")),
        "{report:#?}"
    );
    let errors: Vec<(String, String)> = unjudged(&report)
        .into_iter()
        .filter(|(code, _)| code.starts_with('E') || code.contains("/E"))
        .collect();
    assert_eq!(
        errors.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(),
        ["gsd.security/E101", "gsd.security/E101"],
        "{errors:#?}"
    );
    // an unvouched harness field is refused
    p.edit(
        "specforge-harness",
        "v1.0/01/01-01/T-01-01 status ",
        "v1.0/01/01-01/T-01-01 STATUS ",
    );
    assert!(
        p.report_all()
            .iter()
            .any(|(code, id)| code == "E083" && id.contains("T-01-01")),
        "{:#?}",
        p.report_all()
    );
}

/// The twin mirrors `.planning/`: one `truth` per `must_haves` truth of each `PLAN.md`, and one `summary` per
/// `SUMMARY.md`, each in its plan.
#[test]
fn the_twin_holds_the_truths_and_summaries_of_its_planning() {
    let (truths, summaries) = planning_truths_and_summaries(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../parity/fixtures/vault/.planning"),
    );
    let p = project();
    let plan_of = |node: &Value| {
        let plan = node["fields"]["plan"].as_str().expect("a plan").to_string();
        plan.rsplit('/').next().expect("a plan id").to_string()
    };
    let mut twin_truths: Vec<(String, String)> = p
        .nodes_of("truth")
        .iter()
        .map(|n| {
            (
                plan_of(n),
                n["fields"]["text"].as_str().expect("a text").to_string(),
            )
        })
        .collect();
    twin_truths.sort();
    let mut twin_summaries: Vec<String> = p.nodes_of("summary").iter().map(plan_of).collect();
    twin_summaries.sort();
    assert_eq!((twin_truths.len(), twin_summaries.len()), (3, 2));
    assert_eq!((twin_truths, twin_summaries), (truths, summaries));
}
