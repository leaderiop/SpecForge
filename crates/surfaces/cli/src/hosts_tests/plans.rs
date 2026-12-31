//! A hook's plan the host refuses (D-32(1)): the refusal quotes the plan's entity, file or field name, a guest's
//! text, so the answer a host hands its model and the person writes it through the display door. A key behind ESC and
//! U+202E reaches neither whole or raw, for claude-code, codex and cursor, on a pipe and on a terminal; and no file
//! whose name holds them is written (D-32(7)).

use serde_json::{Value, json};
use specforge_extension_sdk::prelude::{
    ContributionsBuilder, ExtensionMeta, HookEvent, HookOutput,
};
use specforge_project::testing::{CORE, GsdHosts, TestProject, UI, gsd_hosts_sources};
use specforge_test_macros::test as specforge_test;
use specforge_wasm::WasmCallResult;

use super::{hook_on, tree};
use crate::terminal::Facts;

const PLAN: &str = "@p/plan";

/// A pipe, and a terminal.
const SINKS: [Facts; 2] = [
    Facts::PIPED,
    Facts {
        out_terminal: true,
        ..Facts::PIPED
    },
];

/// A key behind ESC and U+202E, as a plan's string holds it (the review's probe).
fn hostile(name: &str) -> String {
    format!("\u{202e}ghp_{name}Ku8jzPde0IgxLd6GncfBAepfJBd0Kh8o\u{1b}[2J")
}

/// `@p/plan` (short `p`): `plan_pre` on pre_tool and `plan_post` on post_tool, both writing, over writes.
fn planner() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some("p".into()),
        ..ExtensionMeta::new(PLAN, "1.0.0")
    });
    for (id, event) in [
        ("plan_pre", HookEvent::PreTool),
        ("plan_post", HookEvent::PostTool),
    ] {
        c.hook(id, event, |h| {
            h.description("Answers a plan")
                .tools(&["write"])
                .writes()
                .handler(|_| Ok(HookOutput::default()));
        });
    }
    c
}

fn project() -> TestProject {
    let project = TestProject::new()
        .config(|c| {
            c["name"] = "p".into();
            c["settings"] = json!({ CORE: {}, UI: {} });
        })
        .enabling(&[CORE, UI, PLAN])
        .installing_enabled();
    for (path, text) in gsd_hosts_sources() {
        project.write(path, text);
    }
    project
}

/// The refused plans: an entity, a file and a field name, each holding a key behind ESC and U+202E; and a field name
/// whose key is joined to the ANSI sequence before it (`bad\u{1b}[2Jghp_…`, the review's probe), which a terminal shows
/// whole once it reads the sequence.
fn plans() -> [(&'static str, Value); 4] {
    [
        (
            "entity",
            json!({"ops": [{"op": "set", "entity": hostile("ENTI"), "field": "goal", "value": "x",
                            "revision": "absent"}]}),
        ),
        (
            "file",
            json!({"ops": [{"op": "create", "kind": "milestone", "id": "N2", "title": "t",
                            "file": format!("{}.spec", hostile("FILE")), "revision": "absent"}]}),
        ),
        (
            "field",
            json!({"ops": [{"op": "create", "kind": "milestone", "id": "N3", "title": "t", "file": "n.spec",
                            "revision": "absent", "fields": {hostile("FLDN"): "x"}}]}),
        ),
        (
            "field after a sequence",
            json!({"ops": [{"op": "create", "kind": "milestone", "id": "N4", "title": "t", "file": "n.spec",
                            "revision": "absent",
                            "fields": {"bad\u{1b}[2Jghp_FLDMKu8jzPde0IgxLd6GncfBAepfJBd0Kh8o": "x"}}]}),
        ),
    ]
}

/// No string of `value` holds a key whole, ESC or U+202E.
fn clean(what: &str, value: &Value) {
    match value {
        Value::String(text) => assert!(
            !text.contains("Ku8jzPde0IgxLd6GncfBAepfJBd0Kh8o")
                && !text.contains(['\u{1b}', '\u{202e}']),
            "{what}: {text:?}"
        ),
        Value::Array(items) => items.iter().for_each(|item| clean(what, item)),
        Value::Object(members) => members.values().for_each(|item| clean(what, item)),
        _ => {}
    }
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_refused_plan_is_quoted_masked_on_every_host() {
    let project = project();
    let file = project.root().join("m.spec");
    let hosts = [
        ("claude-code", "PreToolUse", "PostToolUse"),
        ("codex", "PreToolUse", "PostToolUse"),
        ("cursor", "preToolUse", "postToolUse"),
    ];
    for (name, plan) in plans() {
        for (host, pre, post) in hosts {
            for (id, event, host_event) in [
                ("plan_pre", "pre_tool", pre),
                ("plan_post", "post_tool", post),
            ] {
                for facts in SINKS {
                    let what = format!("{name} {host} {event} {facts:?}");
                    let stdin = json!({"hook_event_name": host_event, "tool_name": "Write", "session_id": "s1",
                                       "cwd": project.root(), "tool_input": {"file_path": file, "content": "x"}});
                    let run = hook_on(
                        &project,
                        GsdHosts::new().serving(planner).answering(
                            PLAN,
                            &format!("hook__{id}"),
                            WasmCallResult::Ok(json!({"plan": plan}).to_string().into_bytes()),
                        ),
                        facts,
                        &format!("p.{id}"),
                        host,
                        &["--event", event, "--tools", "write"],
                        Ok(stdin.to_string().into_bytes()),
                    );
                    assert_eq!(run.out.code, 0, "{what}: {}", run.out.stderr);
                    let reply = run.out.json();
                    clean(&what, &reply);
                    clean(&what, &Value::String(run.out.stderr.clone()));
                    // The refusal is there, its quote masked.
                    assert!(
                        reply.to_string().contains("its plan was refused")
                            && reply.to_string().contains("‹masked›"),
                        "{what}: {reply}"
                    );
                }
            }
        }
    }
    // No file was written but the fixture's own.
    let files: Vec<String> = tree(&project)
        .into_keys()
        .filter(|f| f.ends_with(".spec"))
        .collect();
    assert_eq!(files, ["m.spec", "u.spec"]);
}
