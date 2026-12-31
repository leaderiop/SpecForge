//! The text re-ports of the settings workflows: the planner stall keys of the advanced prompt (v1.20 row 11, upstream
//! #5827) and the executor routing question of new-project and settings (v1.21-v1.22 row 53, upstream #6225).

use super::{HOSTS, rendered, rendered_with};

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

/// The question that asks which executors may run plans, as v1.22.0 words it, and its two answers.
const ROUTING_QUESTION: &str = "Executor for plans: use gsd-executor only, or allow other executors installed on this runtime (named by a plan's agent_hint)?";
const ROUTING_ANSWERS: [(&str, &str); 2] = [
    ("Allow installed executors (Recommended)", "true"),
    ("gsd-executor only", "false"),
];
const ROUTING_KEY: &str = "workflow.agent_hint_routing";

/// The setting keys `text` names, each as a whole word.
fn keys_named(text: &str) -> Vec<&'static str> {
    gsd_core::settings::key_names()
        .filter(|key| {
            let word = format!(
                r"(^|[^A-Za-z0-9_.]){}([^A-Za-z0-9_.]|$)",
                regex::escape(key)
            );
            regex::Regex::new(&word)
                .expect("a key pattern")
                .is_match(text)
        })
        .collect()
}

/// `text` asks the routing question and offers its two answers.
fn asks_the_routing_question(name: &str, text: &str) {
    let at = text
        .find(ROUTING_QUESTION)
        .unwrap_or_else(|| panic!("{name}: never asks which executors may run plans"));
    let question = &text[at..];
    let question = &question[..question.find("\n  }").expect("the question's end")];
    for (answer, _) in ROUTING_ANSWERS {
        assert!(
            question.contains(&format!("label: \"{answer}\"")),
            "{name}: the routing question does not offer {answer:?}"
        );
    }
}

/// v1.22 #53 (upstream #6225, #6211): new-project (its questions and its auto-mode step) and settings ask which
/// executors may run plans and write the answer to `workflow.agent_hint_routing` and no other key. In new-project the
/// lines that map the answer name that key alone and give each answer its value; in settings the section layout
/// gives the question's header that key alone, and the confirmation shows it.
#[test]
fn new_project_and_settings_ask_the_routing_question() {
    let step = "gsd-core/workflows/new-project/steps/auto-mode-config.md";
    let mut new_project: Vec<(String, String)> = rendered("new-project")
        .into_iter()
        .map(|(host, text)| (format!("new-project on {host}"), text))
        .collect();
    let body = gsd_core::prompts::asset(step).unwrap_or_else(|| panic!("{step} is not embedded"));
    new_project.push((step.to_string(), body.to_string()));
    for (name, text) in &new_project {
        asks_the_routing_question(name, text);
        let map = text
            .find("// Map the Executor answer")
            .map(|at| text[at..].split("\n\n").next().expect("a paragraph"))
            .unwrap_or_else(|| panic!("{name}: nothing maps the Executor answer to a setting"));
        assert_eq!(
            keys_named(map),
            [ROUTING_KEY],
            "{name}: the Executor answer is not written to {ROUTING_KEY} alone: {map}"
        );
        for (answer, value) in ROUTING_ANSWERS {
            assert!(
                map.lines()
                    .any(|l| l.contains(&format!("\"{answer}\"")) && l.trim_end().ends_with(value)),
                "{name}: the Executor answer {answer:?} does not map to {value}: {map}"
            );
        }
    }
    for (host, text) in rendered("settings") {
        let name = format!("settings on {host}");
        asks_the_routing_question(&name, &text);
        let item = text
            .find("Executor (`")
            .map(|at| &text[at..at + text[at..].find(')').expect("the item's end")])
            .unwrap_or_else(|| {
                panic!("{name}: the section layout gives the Executor question no key")
            });
        assert_eq!(
            keys_named(item),
            [ROUTING_KEY],
            "{name}: the Executor question writes another key: {item}"
        );
        assert!(
            text.lines()
                .any(|l| l.starts_with("| Executor ") && l.contains("gsd-executor only")),
            "{name}: the confirmation shows no Executor row"
        );
    }
}
