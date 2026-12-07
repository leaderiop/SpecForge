//! `specforge settings` over a project that loads the built `@gsd/core`: what the roster resolves to.

use std::collections::BTreeMap;

use crate::harness::project;

/// `name -> value` of every setting `specforge settings --format json` lists for `@gsd/core`.
fn listed(p: &crate::harness::Project, all: bool) -> BTreeMap<String, serde_json::Value> {
    let mut args = vec!["settings", "--format", "json", "--extension", "@gsd/core"];
    if all {
        args.push("--all");
    }
    let run = p.run(&args);
    assert_eq!(run.code, 0, "settings: {}", run.all());
    let json: serde_json::Value = serde_json::from_str(&run.stdout)
        .unwrap_or_else(|e| panic!("settings prints JSON ({e}): {}", run.all()));
    json["extensions"][0]["settings"]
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

#[test]
fn specforge_settings_lists_gsd_core_defaults() {
    let p = project("empty");
    let defaults = listed(&p, false);
    assert_eq!(
        defaults.len(),
        151,
        "settings with a default (15 of them the balanced profile's model_overrides, 10 the surface clusters)"
    );
    for detected in ["brave_search", "firecrawl", "exa_search", "serply_search"] {
        assert!(
            !defaults.contains_key(detected),
            "{detected} is detected, not defaulted"
        );
    }
    for (name, value) in [
        ("mode", serde_json::json!("interactive")),
        ("granularity", serde_json::json!("standard")),
        ("model_profile", serde_json::json!("balanced")),
        ("resolve_model_ids", serde_json::json!("aliases")),
        ("workflow.inline_plan_threshold", serde_json::json!(2)),
        ("workflow.tdd_mode", serde_json::json!(false)),
        (
            "parallelization.max_concurrent_agents",
            serde_json::json!(3),
        ),
        (
            "effort.routing_tier_defaults.heavy",
            serde_json::json!("xhigh"),
        ),
        ("hooks.context_warning_threshold", serde_json::json!(35)),
    ] {
        assert_eq!(defaults.get(name), Some(&value), "{name}");
    }
    let all = listed(&p, true);
    assert_eq!(
        all.len(),
        236,
        "209 keys (the 10 surface clusters among them), 12 of the 13 families and the 15 model_overrides the profile presets (listed in place of the 13th, `model_overrides.*`)"
    );
    assert!(all.contains_key("models.*") && all.contains_key("review.reviewer_instances.*.*"));
}

#[test]
fn a_family_key_outside_its_list_is_refused() {
    let p = project("empty");
    p.settings(serde_json::json!({ "granularities.fine": "coarse" }));
    let check = p.run(&["check"]);
    assert_eq!(check.code, 1, "check: {}", check.all());
    assert!(
        check.all().contains("E086") && check.all().contains("planning, discuss"),
        "check: {}",
        check.all()
    );
}

#[test]
fn an_explicit_setting_beats_its_default() {
    let p = project("empty");
    p.settings(serde_json::json!({
        "workflow.tdd_mode": true,
        "models.planning": "opus",
        "model_profile_overrides.codex.opus": { "model": "gpt-5" },
    }));
    let check = p.run(&["check"]);
    assert_eq!(check.code, 0, "check: {}", check.all());
    let set = listed(&p, true);
    assert_eq!(set["workflow.tdd_mode"], serde_json::json!(true));
}

/// The parsed `specforge settings --format json` of the project.
fn resolved(p: &crate::harness::Project, env: &[(&str, &str)]) -> serde_json::Value {
    let run = p.run_with(&["settings", "--format", "json"], env);
    assert_eq!(run.code, 0, "settings: {}", run.all());
    serde_json::from_str(&run.stdout).unwrap_or_else(|e| panic!("JSON ({e}): {}", run.all()))
}

fn strings(value: &serde_json::Value) -> Vec<&str> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|v| v.as_str().expect("a string"))
        .collect()
}

fn raised_to_error(resolved: &serde_json::Value) -> Vec<&str> {
    resolved["raised"]
        .as_array()
        .expect("raised")
        .iter()
        .filter(|r| r["severity"] == "error")
        .map(|r| r["code"].as_str().expect("a code"))
        .collect()
}

#[test]
fn gsd_strict_raises_w103_to_an_error() {
    let p = project("empty");
    assert_eq!(raised_to_error(&resolved(&p, &[])), Vec::<&str>::new());
    p.settings(serde_json::json!({ "profile": "gsd-strict" }));
    let strict = resolved(&p, &[]);
    assert!(raised_to_error(&strict).contains(&"gsd/W103"), "{strict}");
    p.settings(serde_json::json!({ "profile": "gsd-plus" }));
    assert!(raised_to_error(&resolved(&p, &[])).contains(&"gsd/W103"));
}

/// The SpecForge gates each profile switches on, as `specforge settings` lists the codes it leaves gated off: none
/// under gsd-compat, all but cross-workstream conflicts (gsd/E517) under gsd-strict, all eight under gsd-plus; and an
/// explicit setting beside the profile beats its preset.
#[test]
fn each_profile_switches_on_its_specforge_gates_and_an_explicit_setting_wins() {
    let p = project("empty");
    let gated = |p: &crate::harness::Project| {
        let r = resolved(p, &[]);
        let all = strings(&r["gated"]);
        [
            "gsd/W407", "gsd/E515", "gsd/E516", "gsd/E517", "gsd/W520", "gsd/E521", "gsd/E533",
            "gsd/E535",
        ]
        .map(|code| all.contains(&code))
    };
    assert_eq!(gated(&p), [true; 8], "gsd-compat gates all eight");
    p.settings(serde_json::json!({ "profile": "gsd-strict" }));
    assert_eq!(
        gated(&p),
        [false, false, false, true, false, false, false, false],
        "strict switches on all but cross-workstream conflicts"
    );
    p.settings(serde_json::json!({ "profile": "gsd-plus" }));
    assert_eq!(gated(&p), [false; 8], "plus switches on all eight");
    p.settings(serde_json::json!({ "profile": "gsd-plus", "specforge.task_commits": false }));
    assert_eq!(
        gated(&p),
        [true, false, false, false, false, false, false, false],
        "an explicit setting beats the profile"
    );
}

#[test]
fn a_secret_is_never_listed_with_its_value() {
    let p = project("empty");
    let listing = p.run_with(&["settings"], &[("BRAVE_API_KEY", "s3cr3t-value")]);
    assert!(!listing.all().contains("s3cr3t-value"), "{}", listing.all());
    // GH_TOKEN emptied: a token in the caller's environment would read as set
    let json = resolved(&p, &[("BRAVE_API_KEY", "s3cr3t-value"), ("GH_TOKEN", "")]);
    assert!(!json.to_string().contains("s3cr3t-value"));
    let core = json["extensions"]
        .as_array()
        .expect("extensions")
        .iter()
        .find(|e| e["extension"] == "@gsd/core")
        .expect("@gsd/core is listed");
    let secrets = core["secrets"].as_array().expect("secrets");
    assert_eq!(secrets.len(), 9);
    let set: Vec<&str> = secrets
        .iter()
        .filter(|s| s["set"] == true)
        .map(|s| s["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(set, ["brave_search_key"]);
    // and a key is refused in the file itself
    p.settings(serde_json::json!({ "brave_search_key": "s3cr3t-value" }));
    let check = p.run(&["check"]);
    assert_eq!(check.code, 1, "check: {}", check.all());
    assert!(check.all().contains("E087"), "check: {}", check.all());
}

/// `specforge check` on a project whose settings are `settings`: its exit code and everything it printed.
fn checked(settings: serde_json::Value) -> (i32, String) {
    let p = project("empty");
    p.settings(settings);
    let check = p.run(&["check"]);
    (check.code, check.all())
}

#[test]
fn context_is_gsds_enum_and_context_profile_is_not_a_setting() {
    assert_eq!(checked(serde_json::json!({ "context": "research" })).0, 0);
    let (code, out) = checked(serde_json::json!({ "context": "keep functions small" }));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("E086") && out.contains("dev, research, review"),
        "{out}"
    );
    let (code, out) = checked(serde_json::json!({ "context_profile": "dev" }));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("context_profile"), "{out}");
}

/// gsd-core ignores `claude_orchestration.min_agent_sdk_version` since v1.21.0 (#6070): it is no setting here, so
/// setting it is refused like any key `@gsd/core` does not declare.
#[test]
fn min_agent_sdk_version_is_no_setting() {
    let p = project("empty");
    p.settings(serde_json::json!({}));
    let key = "claude_orchestration.min_agent_sdk_version";
    let set = p.run(&["settings", "set", "@gsd/core", key, "0.4.0"]);
    assert_ne!(set.code, 0, "{}", set.all());
    assert!(set.all().contains(key), "{}", set.all());
    assert!(!listed(&p, true).contains_key(key), "{key} is listed");
}

/// `hooks.secret_read_exempt` is GSD's list of paths (D-17): `settings set` takes one path as a one-item list, and a
/// settings file that writes anything but a list is refused.
#[test]
fn secret_read_exempt_takes_a_list() {
    let p = project("empty");
    p.settings(serde_json::json!({}));
    let key = "hooks.secret_read_exempt";
    let set = p.run(&["settings", "set", "@gsd/core", key, ".env.production"]);
    assert_eq!(set.code, 0, "{}", set.all());
    assert_eq!(
        listed(&p, false).get(key),
        Some(&serde_json::json!([".env.production"]))
    );
    let (code, out) = checked(serde_json::json!({ key: [".env.production"] }));
    assert_eq!(code, 0, "{out}");
    let (code, out) = checked(serde_json::json!({ key: ".env.production" }));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("E086"), "{out}");
}

/// The line `specforge import` prints for a gsd-core config that sets `serply_search` (`gsd/import/src/settings.rs`)
/// is taken, and the flag has no default: GSD detects it from the key (D-49).
#[test]
fn the_imported_serply_search_line_is_taken() {
    let p = project("empty");
    p.settings(serde_json::json!({}));
    assert!(!listed(&p, false).contains_key("serply_search"));
    let set = p.run(&["settings", "set", "@gsd/core", "serply_search", "true"]);
    assert_eq!(set.code, 0, "{}", set.all());
    assert_eq!(
        listed(&p, false).get("serply_search"),
        Some(&serde_json::json!(true))
    );
}

#[test]
fn the_unset_sentinel_of_a_reviewer_lane_is_accepted() {
    let lanes = serde_json::json!({
        "review.timeouts.claude": -1,
        "review.max_prompt_tokens_per_reviewer.codex": -1,
    });
    let (code, out) = checked(lanes);
    assert_eq!(code, 0, "-1 is GSD's unset: {out}");
    assert_ne!(
        checked(serde_json::json!({ "review.timeouts.claude": -2 })).0,
        0
    );
}

#[test]
fn the_threshold_endpoints_gsd_refuses_are_refused() {
    for refused in [
        serde_json::json!({ "hooks.context_warning_threshold": 0 }),
        serde_json::json!({ "hooks.context_critical_threshold": 100 }),
        serde_json::json!({ "hooks.context_warning_threshold": 101 }),
    ] {
        let (code, out) = checked(refused.clone());
        assert_eq!(code, 1, "{refused}: {out}");
    }
    let (code, out) = checked(serde_json::json!({
        "hooks.context_warning_threshold": 100,
        "hooks.context_critical_threshold": 0,
    }));
    assert_eq!(code, 0, "{out}");
}

/// ADR 0305: a threshold is a number, so a decimal is taken and still bounded.
#[test]
fn a_decimal_threshold_is_taken() {
    let p = project("empty");
    p.settings(serde_json::json!({}));
    for (key, value) in [
        ("hooks.context_warning_threshold", "30.5"),
        ("hooks.context_critical_threshold", "20.25"),
    ] {
        let run = p.run(&["settings", "set", "@gsd/core", key, value]);
        assert_eq!(run.code, 0, "{key}: {}", run.all());
    }
    let check = p.run(&["check"]);
    assert!(!check.all().contains("E086"), "{}", check.all());
}

/// ADR 0305 Limits: the bounds are whole numbers, so a critical threshold of 99.5 (GSD accepts it) is still refused.
#[test]
fn a_decimal_threshold_is_still_bounded() {
    let p = project("empty");
    p.settings(serde_json::json!({}));
    let set = p.run(&[
        "settings",
        "set",
        "@gsd/core",
        "hooks.context_critical_threshold",
        "99.5",
    ]);
    assert_eq!(set.code, 1, "{}", set.all());
    assert!(set.all().contains("E086"), "{}", set.all());
}

/// The planner's stall interval is at most a day, the longest `specforge wait` takes: a longer one refuses when it is
/// set, not at every watch cycle.
#[test]
fn the_stall_interval_is_at_most_a_day() {
    let p = project("empty");
    p.settings(serde_json::json!({}));
    let key = "planner.stall_detect_interval_minutes";
    let set = p.run(&["settings", "set", "@gsd/core", key, "1441"]);
    assert_eq!(set.code, 1, "{}", set.all());
    assert!(set.all().contains("E086"), "{}", set.all());
    let set = p.run(&["settings", "set", "@gsd/core", key, "1440"]);
    assert_eq!(set.code, 0, "{}", set.all());
}

/// The inline-execution threshold is `0`-`10` tasks, as gsd-core's settings table bounds it: eleven refuses when it is
/// set, and the help says what the number counts.
#[test]
fn the_inline_plan_threshold_is_at_most_ten() {
    let p = project("empty");
    p.settings(serde_json::json!({}));
    let key = "workflow.inline_plan_threshold";
    let set = p.run(&["settings", "set", "@gsd/core", key, "11"]);
    assert_eq!(set.code, 1, "{}", set.all());
    assert!(set.all().contains("E086"), "{}", set.all());
    let set = p.run(&["settings", "set", "@gsd/core", key, "10"]);
    assert_eq!(set.code, 0, "{}", set.all());
    let listed = p.run(&["settings", "--extension", "@gsd/core", "--format", "json"]);
    assert!(
        listed
            .all()
            .contains("execute inline instead of spawning a subagent"),
        "{}",
        listed.all()
    );
}
