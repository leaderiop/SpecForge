//! What an extension answers for a person or a model to read on the command line (D-31): a prompt's message, an
//! agent's body and a hook's words are read whole by the runtime, typed prose, and written through the display door
//! here, on a pipe and on a terminal: no key whole, and no member of the message lost. The language server reads none
//! of these answers; MCP's door is proven in `mcp/tests/extension_text.rs`.

use clap::Parser;
use serde_json::{Value, json};
use specforge_project::testing::{CORE, GsdHosts};
use specforge_test_macros::test as specforge_test;
use specforge_wasm::WasmCallResult;

use super::{InstallCli, Out, hook_on, project, run_on, tree, words};
use crate::outcome::OutputFormat;
use crate::terminal::Facts;

/// A GitHub token a guest's text quotes.
const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";

/// A pipe, and a terminal.
const SINKS: [Facts; 2] = [
    Facts::PIPED,
    Facts {
        out_terminal: true,
        ..Facts::PIPED
    },
];

/// A second key, that the display door writes as it writes [`KEY`].
fn other() -> String {
    format!("ghp_KEY2{}", &KEY[8..])
}

/// The fixture, its `export` answering `answer`.
fn answering(export: &str, answer: Value) -> GsdHosts {
    GsdHosts::new().answering(
        CORE,
        export,
        WasmCallResult::Ok(answer.to_string().into_bytes()),
    )
}

/// `out`, stdout and stderr, holds no key whole.
fn holds_no_key(what: &str, out: &Out) {
    for text in [&out.stdout, &out.stderr] {
        assert!(!text.contains(KEY), "{what}: the key whole: {text}");
        assert!(!text.contains(&other()), "{what}: the key whole: {text}");
    }
}

/// `specforge prompt t.plan_phase 03` prints the message masked, in each format, on a pipe and on a terminal: two
/// keys the mask writes alike are two members still.
#[specforge_test(requirement = "FEATURE-071")]
fn a_prompt_message_is_printed_masked_with_every_member() {
    let project = project(json!({}), json!({}));
    let text = json!({KEY: 1, other(): 2, "see": format!("a {KEY}")}).to_string();
    let answer = json!({"messages": [{"role": "user", "text": text}]});
    for facts in SINKS {
        for format in [OutputFormat::Human, OutputFormat::Json] {
            let out = run_on(
                &project,
                answering("prompt__plan_phase", answer.clone()),
                facts,
                |compiled, terminal| {
                    crate::prompt::run_in(
                        compiled,
                        "t.plan_phase",
                        vec!["03".to_string()],
                        format,
                        terminal,
                    )
                },
            );
            assert_eq!(out.code, 0, "{}", out.stderr);
            holds_no_key("prompt", &out);
            let message = match format {
                OutputFormat::Human => out.stdout.lines().next().unwrap().to_string(),
                OutputFormat::Json => out.json()["messages"][0]["text"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            };
            // The keys in order, the second key first: both written, each masked.
            assert_eq!(
                message, r#"{"‹masked›":2,"‹masked›":1,"see":"a ‹masked›"}"#,
                "{facts:?} {format:?}"
            );
        }
    }
}

/// `specforge install` writes an agent's body through the display door: the host's model reads no key.
#[specforge_test(requirement = "FEATURE-013")]
fn an_agent_s_body_is_installed_masked() {
    let project = project(json!({}), json!({}));
    let body = format!("# t-planner\n\nUse {KEY} and {}.\n", other());
    for facts in SINKS {
        let cli = InstallCli::parse_from(words(&project, &["claude-code"], &[]));
        let out = run_on(
            &project,
            answering("render__", json!({"body": body})),
            facts,
            |compiled, terminal| cli.args.run_in(compiled, terminal),
        );
        assert_eq!(out.code, 0, "{}", out.stderr);
        holds_no_key("install", &out);
        let installed = &tree(&project)[".claude/agents/t-planner.md"];
        assert!(!installed.contains(KEY), "{installed}");
        assert!(
            installed.contains("Use ‹masked› and ‹masked›.\n"),
            "{installed}"
        );
    }
}

/// `specforge hook` writes a hook's words through the display door, to Claude Code's model and to the person, and
/// its status line too.
#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_s_words_are_answered_masked() {
    let project = project(json!({}), json!({}));
    let words = format!("see {KEY}\nnext");
    let file = project.root().join("m.spec");
    let write = json!({"hook_event_name": "PreToolUse", "tool_name": "Write", "session_id": "s1",
                       "cwd": project.root(), "tool_input": {"file_path": file, "content": "x"}});
    let status = json!({"model": {"display_name": "M"}, "cwd": project.root()});
    for facts in SINKS {
        let run = hook_on(
            &project,
            answering(
                "hook__write_guard",
                json!({"decision": "deny", "reason": words, "context": words, "notice": words}),
            ),
            facts,
            "t.write_guard",
            "claude-code",
            &["--event", "pre_tool", "--tools", "write"],
            Ok(write.to_string().into_bytes()),
        );
        holds_no_key("hook", &run.out);
        let reply = run.out.json();
        let shown = "see ‹masked›\nnext";
        assert_eq!(
            reply["hookSpecificOutput"]["permissionDecisionReason"], shown,
            "{reply}"
        );
        assert_eq!(
            reply["hookSpecificOutput"]["additionalContext"], shown,
            "{reply}"
        );
        assert_eq!(reply["systemMessage"], shown, "{reply}");
        let run = hook_on(
            &project,
            answering("hook__statusline", json!({"statusline": words})),
            facts,
            "t.statusline",
            "claude-code",
            &["--event", "statusline"],
            Ok(status.to_string().into_bytes()),
        );
        holds_no_key("statusline", &run.out);
        assert_eq!(run.out.stdout, "see ‹masked›\\nnext\n");
    }
}
