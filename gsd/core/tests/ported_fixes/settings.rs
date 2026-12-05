//! The text re-ports of the settings workflows: the planner stall keys of the advanced prompt (v1.20 row 11, upstream
//! #5827).

use super::{HOSTS, rendered_with};

/// The text of the advanced settings workflow as `/gsd-config --advanced` renders it on `host`: from its purpose to
/// its success criteria.
fn advanced(host: &str) -> String {
    let text = rendered_with("config", host, &[("advanced", "true")]);
    let start = text
        .find("Interactive configuration of GSD power-user knobs")
        .unwrap_or_else(|| panic!("{host}: config renders no advanced settings workflow"));
    let rest = &text[start..];
    let end = rest
        .find("</success_criteria>")
        .expect("the advanced workflow's success criteria");
    rest[..end].to_string()
}

/// The text of `text` from the first `open` to the next `close` after it (or to its end).
fn between<'a>(text: &'a str, open: &str, close: &str) -> &'a str {
    let start = text.find(open).unwrap_or_else(|| panic!("no {open:?}"));
    let rest = &text[start..];
    let end = rest[open.len()..]
        .find(close)
        .map_or(rest.len(), |at| at + open.len());
    &rest[..end]
}

/// v1.20 #11 (upstream #5827): the advanced prompt sets the planner's stall threshold and check interval. Both keys
/// are read with their declared defaults, asked in the planning section only while stall detection is on, with their
/// declared bounds (`planner.stall_threshold_minutes` >= 1, `planner.stall_detect_interval_minutes` 1 to 1440), merged
/// under `planner` by the settings verb, and confirmed.
#[test]
fn the_advanced_settings_prompt_sets_the_planner_stall_keys() {
    const KEYS: [(&str, &str, &str, &str); 2] = [
        (
            "planner.stall_threshold_minutes",
            "10",
            "Planner stall threshold (minutes)?",
            "Integer >= 1. Default: 10.",
        ),
        (
            "planner.stall_detect_interval_minutes",
            "5",
            "Planner stall check interval (minutes)?",
            "Integer from 1 to 1440. Default: 5.",
        ),
    ];
    for host in HOSTS {
        let text = advanced(host);
        let read = between(&text, "<step name=\"read_current\">", "</step>");
        let planning = between(&text, "### Section 1 — Planning Tuning", "### Section 2");
        let timing = between(planning, "**1b — Stall timing.**", "**1c");
        let update = between(&text, "<step name=\"update_config\">", "</step>");
        let confirm = between(&text, "<step name=\"confirm\">", "</step>");
        assert!(
            timing
                .contains("Ask only when `planner.stall_detection_enabled` is effectively `true`"),
            "{host}: the stall timing is not asked only while stall detection is on"
        );
        for (key, default, question, bounds) in KEYS {
            assert!(
                read.contains(&format!("- `{key}` (default: `{default}`)")),
                "{host}: read_current does not read {key} with its default {default}"
            );
            assert!(
                timing.contains(key) && timing.contains(question) && timing.contains(bounds),
                "{host}: the planning section does not ask for {key} ({question} {bounds})"
            );
            let field = key.trim_start_matches("planner.");
            assert!(
                update.contains(&format!("\"{field}\": <new|existing>")),
                "{host}: update_config does not merge {key} under planner"
            );
            assert!(
                confirm.contains(&format!("| {key} ")),
                "{host}: the confirmation shows no {key} row"
            );
        }
        assert!(
            update.contains("`specforge settings set @gsd/core <key> <value>`"),
            "{host}: update_config does not write through the settings verb"
        );
    }
}
