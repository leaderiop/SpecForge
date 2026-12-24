//! `specforge hook` for a hook an install wired and the registry refuses now (D-36(4)): the extension is still named in
//! `specforge.json`, so its line answers by its own policy and says why. And where a deny is given (D-36(5)): only on
//! what stops an action before it happens.

use serde_json::{Value, json};
use specforge_common::codes;
use specforge_extension_sdk::DeclaredCategory;
use specforge_extension_sdk::prelude::{ContributionsBuilder, ExtensionMeta};
use specforge_project::testing::{GsdHosts, TestProject};
use specforge_test_macros::test as specforge_test;

use super::hook_on;
use crate::terminal::Facts;

const GUARDS: &str = "@g/guards";

fn guards(short: &str, surfaces: Value) -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some(short.to_string()),
        ..ExtensionMeta::new(GUARDS, "1.0.0")
    });
    c.raw_category(DeclaredCategory::Surfaces, json!([surfaces]));
    c
}

fn one(extra: Value) -> Value {
    let mut hook = json!({"id": "guard", "description": "G", "event": "pre_tool", "export": "hook__guard",
        "on_failure": "deny"});
    for (key, value) in extra.as_object().unwrap() {
        hook[key] = value.clone();
    }
    json!({ "hooks": [hook] })
}

fn project() -> TestProject {
    TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[GUARDS])
        .installing_enabled()
}

/// The event a host sends for `event`, a call of `tool` for the ones that take one.
fn sent(project: &TestProject, host: &str, event: &str, tool: &str, input: &Value) -> Value {
    let name = |claude: &str, cursor: &str| {
        if host == "cursor" {
            cursor.into()
        } else {
            Value::from(claude)
        }
    };
    let mut sent = json!({"cwd": project.root(), "workspace_roots": [project.root()]});
    sent["hook_event_name"] = match event {
        "pre_tool" => name("PreToolUse", "preToolUse"),
        "post_tool" => name("PostToolUse", "postToolUse"),
        "user_prompt" => name("UserPromptSubmit", "beforeSubmitPrompt"),
        "session_start" => name("SessionStart", "sessionStart"),
        "stop" => name("Stop", "stop"),
        _ => name("SubagentStop", "subagentStop"),
    };
    if event.ends_with("_tool") {
        sent["tool_name"] = tool.into();
        sent["tool_input"] = input.clone();
    }
    sent
}

/// What the line `route` with the policy `policy`, installed for `event`, answers on `host`: whether it denies, and all
/// it said.
fn answer(
    build: fn() -> ContributionsBuilder,
    route: &str,
    (host, event, policy): (&str, &str, &str),
    (tool, input): (&str, Value),
) -> (bool, String) {
    let project = project();
    let run = hook_on(
        &project,
        GsdHosts::new().serving(build),
        Facts::PIPED,
        route,
        host,
        &["--event", event, "--on-failure", policy],
        Ok(sent(&project, host, event, tool, &input)
            .to_string()
            .into_bytes()),
    );
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    let said = run.out.stdout;
    let denied = [
        "\"deny\"",
        "\"block\"",
        "\"continue\":false",
        "followup_message",
    ]
    .iter()
    .any(|word| said.contains(word));
    (denied, said + &run.out.stderr)
}

const HOSTS: [&str; 3] = ["claude-code", "codex", "cursor"];

/// What a guest turned into, how it says it, and what the reason names.
type Refused = (&'static str, fn() -> ContributionsBuilder, String);

#[specforge_test(requirement = "FEATURE-013")]
fn a_refused_hook_of_a_loaded_extension_denies_and_says_why() {
    let refused: [Refused; 6] = [
        (
            "a tool class no host maps",
            || guards("g", one(json!({"tools": ["mcp:a b/x"]}))),
            codes::W021.to_string(),
        ),
        (
            "a glob that is code",
            || guards("g", one(json!({"paths": ["a'b/**"]}))),
            codes::W021.to_string(),
        ),
        (
            "a time limit over the host's",
            || guards("g", one(json!({"timeout_ms": 99_999_999}))),
            codes::W021.to_string(),
        ),
        (
            "another contribution",
            || {
                guards(
                    "g",
                    json!({"agents": [{"id": "Bad Id", "description": "A", "tools": ["read"]}]}),
                )
            },
            codes::W021.to_string(),
        ),
        (
            "a short name that is none",
            || guards("G 1", one(json!({}))),
            codes::E030.to_string(),
        ),
        (
            "a short name of SpecForge's",
            || guards("check", one(json!({}))),
            GUARDS.to_string(),
        ),
    ];
    let shell = || ("Bash", json!({"command": "ls"}));
    for host in HOSTS {
        for (name, build, why) in &refused {
            let (denied, said) = answer(*build, "g.guard", (host, "pre_tool", "deny"), shell());
            assert!(denied && said.contains(why), "{host}: {name}: {said}");
            // The way out, and a line that allows on failure.
            let mend = (
                "Write",
                json!({"file_path": "specforge.json", "content": "{}"}),
            );
            let (denied, said) = answer(*build, "g.guard", (host, "pre_tool", "deny"), mend);
            assert!(!denied, "{host}: {name}: {said}");
            let (denied, said) = answer(*build, "g.guard", (host, "pre_tool", "allow"), shell());
            assert!(!denied && said.contains(why), "{host}: {name}: {said}");
        }
        // Gone on purpose: the hook of an extension that had nothing refused, and one of no extension there is.
        let kept: fn() -> ContributionsBuilder = || guards("g", one(json!({"tools": ["read"]})));
        for route in ["g.gone", "other.guard"] {
            let (denied, said) = answer(kept, route, (host, "pre_tool", "deny"), shell());
            assert!(
                !denied && said.contains("unknown_hook"),
                "{host}: {route}: {said}"
            );
        }
    }
}

/// Held at a `stop` the agent could never end, and at a prompt the person could not ask for the repair (D-36(5)).
#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_that_cannot_judge_denies_only_what_stops_an_action() {
    let refused: fn() -> ContributionsBuilder =
        || guards("g", one(json!({"tools": ["mcp:a b/x"]})));
    for host in HOSTS {
        for event in [
            "stop",
            "subagent_stop",
            "user_prompt",
            "session_start",
            "post_tool",
        ] {
            let (denied, said) = answer(
                refused,
                "g.guard",
                (host, event, "deny"),
                ("Bash", json!({"command": "ls"})),
            );
            assert!(!denied, "{host}: {event}: {said}");
            assert!(
                said.contains(&codes::W021.to_string()),
                "{host}: {event}: {said}"
            );
        }
    }
    // The reason is context where the host takes one.
    let start = answer(
        refused,
        "g.guard",
        ("claude-code", "session_start", "deny"),
        ("", json!({})),
    );
    assert!(
        start.1.contains("additionalContext") && start.1.contains("it is let through"),
        "{}",
        start.1
    );
}

/// In a project that can say it, a hook's own `on_failure` and its own answer stand on every event.
#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_a_project_declares_keeps_its_own_word_on_every_event() {
    let failing: fn() -> ContributionsBuilder = || guards("g", one(json!({"event": "stop"})));
    let (denied, said) = answer(
        failing,
        "g.guard",
        ("claude-code", "stop", "deny"),
        ("", json!({})),
    );
    assert!(denied && said.contains(&codes::E028.to_string()), "{said}");
}
