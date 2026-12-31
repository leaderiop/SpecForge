//! The vault twin's answers to every field of gsd-tools' `init execute-phase` and `init plan-phase` (parity suite,
//! `gsd/parity/goldens/vault/`, recorded on gsd-core 1.24.0 by `record-security.sh`): the threat IDs
//! (`parity_scenario`), and here every other field, compared with the twin's answer or named with the reason it does
//! not carry it. gsd-tools reads `.planning/config.json`; the twin carries the settings `specforge gsd import` prints
//! for that file (ADR 0391 D6: the import prints `specforge settings set` lines and never writes `specforge.json`),
//! set as a person pastes them.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::accounted::accounted;
use super::harness::{Project, vault};

fn golden(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parity/goldens/vault")
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// A `specforge settings set` line's words after `set`, each with whether it was single-quoted: POSIX quoting as the
/// import writes it (`'…'`, a `'` written `'\''`).
fn words(line: &str) -> Vec<(String, bool)> {
    let (mut out, mut word, mut quoted, mut in_quote, mut started) =
        (Vec::new(), String::new(), false, false, false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_quote = !in_quote;
                quoted = true;
                started = true;
            }
            '\\' if !in_quote => {
                word.extend(chars.next());
                started = true;
            }
            ' ' if !in_quote => {
                if started {
                    out.push((std::mem::take(&mut word), quoted));
                }
                (quoted, started) = (false, false);
            }
            _ => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push((word, quoted));
    }
    out
}

/// The vault twin, `@gsd/security` loaded, with the settings `specforge gsd import --dry-run` prints for the vault's
/// `.planning/config.json` set under each extension the lines name.
fn configured() -> Project {
    let importer = vault()
        .without_spec()
        .with_builtins(&["@gsd/import"])
        .with_extension("@gsd/security", "GSD_SECURITY_WASM");
    let run = importer.run(&["gsd", "import", "--dry-run"]);
    assert_eq!(run.code, 0, "{}", run.all());
    let mut by_extension: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for line in run
        .stdout
        .lines()
        .filter_map(|l| l.trim().strip_prefix("specforge settings set "))
    {
        let w = words(line);
        let value = match w.as_slice() {
            [_, _, (flag, false), (text, _)] if flag == "--value-json" => {
                serde_json::from_str(text).expect("--value-json is JSON")
            }
            [_, _, (text, true)] => Value::String(text.clone()),
            [_, _, (text, false)] => serde_json::from_str(text).expect("a bare word is JSON"),
            _ => panic!("a settings line: {line}"),
        };
        by_extension
            .entry(w[0].0.clone())
            .or_default()
            .insert(w[1].0.clone(), value);
    }
    let p = vault().with_extension("@gsd/security", "GSD_SECURITY_WASM");
    let core = by_extension.remove("@gsd/core").expect("core's lines");
    assert!(
        core.contains_key("granularity") && core.contains_key("workflow.research"),
        "{core:?}"
    );
    p.settings(Value::Object(core));
    for (extension, settings) in by_extension {
        p.settings_of(&extension, Value::Object(settings));
    }
    p
}

/// The values `specforge settings` resolves for `@gsd/core`'s keys.
fn settings(p: &Project) -> BTreeMap<String, Value> {
    let run = p.run(&["settings", "--extension", "@gsd/core", "--format", "json"]);
    assert_eq!(run.code, 0, "{}", run.all());
    let listed: Value = serde_json::from_str(&run.stdout).expect("settings prints JSON");
    listed["extensions"][0]["settings"]
        .as_array()
        .expect("settings")
        .iter()
        .map(|s| {
            (
                s["name"].as_str().expect("a name").to_string(),
                s["value"].clone(),
            )
        })
        .collect()
}

/// The nodes `specforge query <name> --depth 1` prints.
fn neighbours(p: &Project, name: &str) -> Vec<Value> {
    let run = p.run(&["query", name, "--depth", "1", "--format", "json"]);
    assert_eq!(run.code, 0, "query {name}: {}", run.all());
    let graph: Value = serde_json::from_str(&run.stdout).expect("query prints JSON");
    graph["nodes"].as_array().expect("nodes").clone()
}

/// The model gsd-tools names for an agent: the twin's `model_overrides.<agent>`, a host tier, as the alias each tier
/// stands for (`src/settings/models.rs`: heavy is opus, standard sonnet, light haiku).
fn model(settings: &BTreeMap<String, Value>, agent: &str) -> Value {
    let tier = &settings[&format!("model_overrides.{agent}")];
    match tier.as_str() {
        Some("heavy") => "opus".into(),
        Some("standard") => "sonnet".into(),
        Some("light") => "haiku".into(),
        _ => tier.clone(),
    }
}

/// The twin's answer to the fields both `init` commands share for the phase `number`, and those of each.
fn twin_init(p: &Project, number: &str) -> Map<String, Value> {
    let s = settings(p);
    let id = format!("v1.0/{number}");
    let nodes = neighbours(p, &id);
    let phase = nodes
        .iter()
        .find(|n| n["id"] == id.as_str())
        .expect("the phase");
    let f = &phase["fields"];
    let beside = |kind: &str| nodes.iter().any(|n| n["kind"] == kind);
    let mut plans: Vec<(String, Value)> = nodes
        .iter()
        .filter(|n| n["kind"] == "plan")
        .map(|n| {
            let name = n["id"]
                .as_str()
                .and_then(|i| i.rsplit('/').next())
                .expect("a name");
            (name.to_string(), n["fields"].clone())
        })
        .collect();
    plans.sort_by(|a, b| a.0.cmp(&b.0));
    let summarized = |name: &str| {
        neighbours(p, &format!("{id}/{name}"))
            .iter()
            .any(|n| n["kind"] == "summary" && n["fields"]["plan"] == format!("{id}/{name}"))
    };
    let file = |name: &str, suffix: &str| Value::String(format!("{name}-{suffix}.md"));
    let incomplete: Vec<&str> = plans
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| !summarized(name))
        .collect();
    let of_status = |status: &str| -> Vec<Value> {
        plans
            .iter()
            .filter(|(_, fields)| fields["status"] == status)
            .map(|(name, _)| file(name, "PLAN"))
            .collect()
    };
    let runnable: Vec<Value> = plans
        .iter()
        .filter(|(name, fields)| {
            incomplete.contains(&name.as_str()) && fields["status"] != "blocked"
        })
        .map(|(name, _)| file(name, "PLAN"))
        .collect();
    let requirements: Vec<&str> = f["requirements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let report = p.run(&["gsd", "progress-report", "--format", "json"]);
    let report: Value = serde_json::from_str(&report.stdout).expect("progress-report prints JSON");
    let label = report["phases"]
        .as_array()
        .expect("phases")
        .iter()
        .find(|ph| ph["number"] == number)
        .expect("the phase's label")["status"]
        .clone();
    // The verify commands of the phases before this one (none before phase 01).
    let prior: Vec<Value> = p
        .nodes_of("task")
        .iter()
        .filter(|t| {
            t["id"]
                .as_str()
                .and_then(|i| i.split('/').nth(1))
                .is_some_and(|ph| ph < number)
        })
        .flat_map(|t| {
            t["fields"]["verify"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|row| row.get("automated").cloned())
        .collect();
    let project = p.nodes_of("project");
    let setting = |key: &str| {
        s.get(key)
            .cloned()
            .unwrap_or_else(|| panic!("no setting {key}"))
    };
    let fields = json!({
        "executor_model": model(&s, "gsd-executor"),
        "verifier_model": model(&s, "gsd-verifier"),
        "researcher_model": model(&s, "gsd-phase-researcher"),
        "planner_model": model(&s, "gsd-planner"),
        "checker_model": model(&s, "gsd-plan-checker"),
        "tdd_mode": setting("workflow.tdd_mode"),
        "parallelization": setting("parallelization"),
        "context_window": setting("context_window"),
        "branching_strategy": setting("git.branching_strategy"),
        "phase_branch_template": setting("git.phase_branch_template"),
        "milestone_branch_template": setting("git.milestone_branch_template"),
        "verifier_enabled": setting("workflow.verifier"),
        "granularity": setting("granularity"),
        "research_enabled": setting("workflow.research"),
        "plan_checker_enabled": setting("workflow.plan_check"),
        "nyquist_validation_enabled": setting("workflow.nyquist_validation"),
        "text_mode": setting("workflow.text_mode"),
        "auto_advance": setting("workflow.auto_advance"),
        "mode": setting("mode"),
    });
    let phase_fields = json!({
        "phase_found": true,
        // The phase's directory as gsd-tools lays it out: `NN-slug`, from the twin's number and slug.
        "phase_dir": format!("<project>/.planning/phases/{number}-{}", f["slug"].as_str().expect("a slug")),
        "expected_phase_dir": Value::Null,
        "phase_number": number,
        "padded_phase": number,
        "phase_name": phase["title"],
        "phase_slug": f["slug"],
        "phase_req_ids": if requirements.is_empty() { Value::Null } else { requirements.join(", ").into() },
        "phase_status": label,
        "plans": plans.iter().map(|(name, _)| file(name, "PLAN")).collect::<Vec<_>>(),
        "summaries": plans.iter().filter(|(name, _)| summarized(name)).map(|(name, _)| file(name, "SUMMARY")).collect::<Vec<_>>(),
        "incomplete_plans": incomplete.iter().map(|name| file(name, "PLAN")).collect::<Vec<_>>(),
        "plan_count": plans.len(),
        "incomplete_count": incomplete.len(),
        "has_plans": !plans.is_empty(),
        "halted_plans": of_status("halted"),
        // gsd-tools names each blocked plan's halted blockers; the twin's computed status says which are blocked
        // (`parity_plans::twin_index` compares the blockers themselves): none here.
        "blocked_by": of_status("blocked").iter().map(|plan| (plan.as_str().unwrap_or_default().to_string(), json!([]))).collect::<Map<String, Value>>(),
        "runnable_plans": runnable,
        "runnable_count": runnable.len(),
        "has_research": beside("research"),
        "has_context": beside("context"),
        "has_reviews": beside("review"),
        "has_spec": beside("phase_spec"),
        "branch_name": f.get("branch").cloned().unwrap_or(Value::Null),
        "prior_verify_commands": prior,
        "project_title": project.first().expect("the project")["title"],
    });
    // Two objects: a single `json!` of every field passes the macro's recursion limit.
    let mut all = fields.as_object().expect("an object").clone();
    all.extend(phase_fields.as_object().expect("an object").clone());
    all
}

const PATHS: &str = "a path or the existence of a `.planning/` file; the twin reads no `.planning/` file, its state is \
                     the graph (ADR 0343 D3)";
const MILESTONE: &str = "gsd-tools reads the milestone from STATE.md, which names none; the twin answers its \
                         milestone, v1.0";
const AGENTS: &str = "the host install's agents; `specforge gsd install` installs them, and the twin is a project, \
                      not an install (ACCEPTANCE.md, Agents)";

/// The fields of both `init` commands the twin does not carry, each with its reason.
const NAMED: [(&str, &str); 19] = [
    (
        "commit_docs",
        "not applicable: there is no `.planning/` to commit (core/spec/settings.md, the keys not applicable)",
    ),
    (
        "sub_repos",
        "not applicable: a sub-repository is another SpecForge project (core/spec/settings.md)",
    ),
    ("milestone_version", MILESTONE),
    ("milestone_name", MILESTONE),
    ("milestone_slug", MILESTONE),
    ("state_exists", PATHS),
    ("roadmap_exists", PATHS),
    ("config_exists", PATHS),
    ("planning_exists", PATHS),
    ("state_path", PATHS),
    ("roadmap_path", PATHS),
    ("config_path", PATHS),
    ("requirements_path", PATHS),
    ("project_root", PATHS),
    ("agents_installed", AGENTS),
    ("missing_agents", AGENTS),
    ("agents_dir", AGENTS),
    ("agent_runtime", AGENTS),
    (
        "section_manifest",
        "the workflow file's conditional sections for the host to read; SpecForge renders a prompt whole \
         (ACCEPTANCE.md, CLI modules: section-manifest.cjs is not applicable, `parity_roster/modules.rs`)",
    ),
];

/// The fields of `init plan-phase` alone the twin does not carry.
const NAMED_PLAN: [(&str, &str); 3] = [
    (
        "auto_chain_active",
        "the auto-mode runtime flag `workflow._auto_chain_active`, not a setting of a project (cutover.rs: \
         check.auto-mode reads the auto-mode runtime flags, not a rule)",
    ),
    (
        "context_scope",
        "how much of NN-CONTEXT.md gsd-tools could read; the twin reads no file",
    ),
    (
        "patterns_path",
        "a phase's NN-PATTERNS.md, the `pattern_map` kind of `@gsd/codebase` (core/spec/README.md), which the \
         vault does not load",
    ),
];

/// The fields both inits answer that the twin answers the same.
const COMPARED: [&str; 12] = [
    "padded_phase",
    "phase_dir",
    "phase_found",
    "phase_name",
    "phase_number",
    "phase_req_ids",
    "phase_slug",
    "plan_count",
    "project_title",
    "tdd_mode",
    "threat_id_duplicate_count",
    "threat_id_duplicates",
];

/// The fields of `init execute-phase` alone that the twin answers the same.
const COMPARED_EXECUTE: [&str; 17] = [
    "blocked_by",
    "branch_name",
    "branching_strategy",
    "context_window",
    "executor_model",
    "halted_plans",
    "incomplete_count",
    "incomplete_plans",
    "milestone_branch_template",
    "parallelization",
    "phase_branch_template",
    "plans",
    "runnable_count",
    "runnable_plans",
    "summaries",
    "verifier_enabled",
    "verifier_model",
];

/// The fields of `init plan-phase` alone that the twin answers the same.
const COMPARED_PLAN: [&str; 18] = [
    "auto_advance",
    "checker_model",
    "expected_phase_dir",
    "granularity",
    "has_context",
    "has_plans",
    "has_research",
    "has_reviews",
    "has_spec",
    "mode",
    "nyquist_validation_enabled",
    "phase_status",
    "plan_checker_enabled",
    "planner_model",
    "prior_verify_commands",
    "research_enabled",
    "researcher_model",
    "text_mode",
];

/// Every field of `init execute-phase` (phases 1 and 2) and `init plan-phase` (phase 1): the threat IDs are
/// `parity_scenario`'s, every other field the twin's answer or named with its reason. The compared fields are listed,
/// so a field gsd-tools adds or drops fails `accounted` either way, and every named field is one a golden answers.
#[test]
fn the_init_fields_are_the_twins() {
    let p = configured();
    let mut answered: Vec<String> = Vec::new();
    for (name, number, plan) in [
        ("init-execute-phase-1", "01", false),
        ("init-execute-phase-2", "02", false),
        ("init-plan-phase-1", "01", true),
    ] {
        let theirs = golden(name);
        let twin = twin_init(&p, number);
        let threats = ["threat_id_duplicates", "threat_id_duplicate_count"];
        let named: Vec<(&str, &str)> = NAMED
            .iter()
            .chain(if plan { NAMED_PLAN.as_slice() } else { &[] })
            .filter(|(field, _)| theirs.get(*field).is_some())
            .copied()
            .collect();
        let compared: Vec<&str> = COMPARED
            .iter()
            .chain(if plan {
                COMPARED_PLAN.as_slice()
            } else {
                COMPARED_EXECUTE.as_slice()
            })
            .copied()
            .collect();
        accounted(name, &theirs, &compared, &named);
        answered.extend(theirs.as_object().expect("an object").keys().cloned());
        for field in compared.iter().filter(|f| !threats.contains(f)) {
            assert!(
                twin.contains_key(*field),
                "{name}: the twin answers {field}"
            );
            assert_eq!(&twin[*field], &theirs[*field], "{name} {field}");
        }
    }
    for (field, _) in NAMED.iter().chain(NAMED_PLAN.iter()) {
        assert!(
            answered.iter().any(|k| k == field),
            "{field} is named, and no golden answers it"
        );
    }
}
