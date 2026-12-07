//! Golden outputs of `prompts/list` and `prompts/get` for every core
//! prompt, over one project on disk. They pin what the
//! prompts answer; a change to a prompt's output shows here as a snapshot
//! diff, in the commit that makes it.

use serde_json::{Value, json};
use specforge_mcp::McpServer;
use specforge_test::prelude::*;

use crate::support::{
    Logged, Serve, Served, TestExtension, TestProject, agent_plan, events, logged,
};

/// The project the prompts read: `@specforge/checks` and `@gsd/core`
/// loaded, a chain `v1.0/01 - LOGIN-01 - v1.0/02 - SESSION-01 - v1.0/03`
/// through the v2 requirements each phase lists (two hops apart at most,
/// since the phases share milestone `v1.0`), and four source files, none
/// collected (no anchor). The review cases read [`review_server`].
pub(crate) fn project() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("spec")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("specforge.json"),
        json!({
            "name": "probe",
            "version": "0.1.0",
            "spec_root": "spec",
            "extensions": ["@specforge/checks", "@gsd/core"],
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("spec/main.spec"),
        r#"requirement LOGIN-01 "Login" {
  text     "Users can sign in"
  category "auth"
  tier     v2
}
requirement SESSION-01 "Session" {
  text     "Sessions expire"
  category "auth"
  tier     v2
}
milestone v1.0 "One" {
}
phase 01 "Alpha" {
  milestone        v1.0
  slug             "alpha"
  goal             "first"
  requirements     [LOGIN-01]
  success_criteria ["alpha starts", "alpha works"]
}
phase 02 "Beta" {
  milestone        v1.0
  slug             "beta"
  goal             "second"
  requirements     [LOGIN-01, SESSION-01]
  success_criteria ["beta starts", "beta works"]
}
phase 03 "Delta" {
  milestone        v1.0
  slug             "delta"
  goal             "fourth"
  requirements     [SESSION-01]
  success_criteria ["delta starts", "delta works"]
}
"#,
    )
    .unwrap();
    std::fs::write(root.join("src/login.rs"), "pub fn login() {}\n").unwrap();
    for file in ["logout.rs", "session.rs", "lib.rs"] {
        std::fs::write(root.join("src").join(file), "pub fn stub() {}\n").unwrap();
    }
    dir
}

/// A server for `dir`, as `specforge mcp <dir>` starts it, initialized.
pub(crate) fn server(dir: &tempfile::TempDir) -> Logged {
    let mut server = logged(McpServer::with_project_root(dir.path().to_path_buf()));
    send(&mut server, "initialize", json!({}));
    server
}

pub(crate) fn send(server: &mut McpServer, method: &str, params: Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let reply = server.handle_message(&message.to_string()).unwrap();
    serde_json::from_str(&reply).unwrap()
}

pub(crate) fn get(server: &mut McpServer, prompt: &str, arguments: Value) -> Value {
    send(
        server,
        "prompts/get",
        json!({"name": format!("specforge://prompts/{prompt}"), "arguments": arguments}),
    )
}

/// The reply as the snapshots record it: an error's code, message and
/// data; else the message layout (`turns`: an instruction then the
/// payload as a second message; `inline`: one user message carrying the
/// payload after `## Reference Data`), each message's role, the
/// instruction and the payload parsed as JSON. Inference guides come from
/// the vendored extension manifests, so they read `[guide]`; the project
/// root reads `[root]`.
fn shape(reply: &Value, root: &std::path::Path) -> Value {
    let shaped = if let Some(error) = reply.get("error") {
        json!({"error": error})
    } else {
        let result = &reply["result"];
        let messages = result["messages"].as_array().cloned().unwrap_or_default();
        let roles: Vec<Value> = messages.iter().map(|m| m["role"].clone()).collect();
        let text = |i: usize| messages[i]["content"]["text"].as_str().unwrap_or_default();
        let (layout, instruction, payload) = if messages.len() == 1 {
            let (instruction, data) = text(0)
                .split_once("\n\n## Reference Data\n")
                .unwrap_or((text(0), "null"));
            ("inline", instruction.to_string(), data.to_string())
        } else {
            ("turns", text(0).to_string(), text(1).to_string())
        };
        let mut shaped = json!({
            "layout": layout,
            "roles": roles,
            "instruction": instruction,
            "payload": serde_json::from_str::<Value>(&payload).unwrap_or(Value::String(payload)),
        });
        if let Some(description) = result.get("description") {
            shaped["description"] = description.clone();
        }
        shaped
    };
    redact(shaped, root)
}

fn redact(value: Value, root: &std::path::Path) -> Value {
    let roots: Vec<String> = [
        root.to_path_buf(),
        std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf()),
    ]
    .iter()
    .map(|p| p.display().to_string())
    .collect();
    fn walk(value: Value, key: Option<&str>, roots: &[String]) -> Value {
        match value {
            Value::String(_) if key == Some("inference_guide") => Value::from("[guide]"),
            Value::String(text) => {
                let mut text = text;
                for root in roots {
                    text = text.replace(root.as_str(), "[root]");
                }
                Value::String(text)
            }
            Value::Array(items) => {
                Value::Array(items.into_iter().map(|v| walk(v, None, roots)).collect())
            }
            Value::Object(map) => Value::Object(
                map.into_iter()
                    .map(|(k, v)| {
                        let v = walk(v, Some(&k), roots);
                        (k, v)
                    })
                    .collect(),
            ),
            other => other,
        }
    }
    let mut roots = roots;
    // The canonical root first: it is the longer one on macOS (/private/var).
    roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
    walk(value, None, &roots)
}

/// Snapshot each `(name, prompt, arguments)` case against one server.
fn pin(cases: &[(&str, &str, Value)]) {
    let dir = project();
    let mut server = server(&dir);
    for (name, prompt, arguments) in cases {
        let reply = get(&mut server, prompt, arguments.clone());
        insta::assert_json_snapshot!(*name, shape(&reply, dir.path()));
    }
}

/// Every prompt's payload is valid against the schema its type derives
/// (unlinked: the reflection test holds that schema to the spec).
#[test]
fn every_rendered_payload_conforms_to_its_derived_schema() {
    let dir = project();
    let mut server = server(&dir);
    let cases: &[(&str, Value)] = &[
        (
            "context",
            json!({"entity_id": "v1.0/01", "structural_constraints": "v1.0/02"}),
        ),
        ("review", json!({})),
        ("review", json!({"entity_id": "v1.0/01"})),
        ("trace", json!({"entity_id": "v1.0/01"})),
        ("explore", json!({})),
        ("infer", json!({})),
        ("infer", json!({"scope": "kind:requirement"})),
        ("infer", json!({"scope": "file:src/login.rs"})),
        ("infer", json!({"scope": "plan"})),
        ("infer", json!({"scope": "workflow"})),
    ];
    for (prompt, arguments) in cases {
        let spec = specforge_mcp::prompts::core_prompt(&format!("specforge://prompts/{prompt}"))
            .expect("a core prompt");
        let reply = get(&mut server, prompt, arguments.clone());
        let text = reply["result"]["messages"][1]["content"]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{prompt} {arguments}: {reply}"));
        let payload: Value = serde_json::from_str(text).unwrap();
        let violations = specforge_common::shape::violations(spec.payload_schema(), &payload);
        assert!(
            violations.is_empty(),
            "{prompt} {arguments}: {violations:#?}"
        );
    }
}

#[test]
fn prompt_golden_list() {
    let dir = project();
    let mut server = server(&dir);
    let reply = send(&mut server, "prompts/list", json!({}));
    insta::assert_json_snapshot!("01_list", reply["result"]);
}

#[test]
fn prompt_golden_context() {
    pin(&[
        (
            "02_context_alpha",
            "context",
            json!({"entity_id": "v1.0/01"}),
        ),
        (
            "03_context_constraints_csv",
            "context",
            json!({"entity_id": "v1.0/01", "structural_constraints": "SESSION-01, v1.0/02"}),
        ),
        (
            "04_context_constraints_array",
            "context",
            json!({"entity_id": "v1.0/01", "structural_constraints": ["SESSION-01"]}),
        ),
        (
            "05_context_constraint_ghost",
            "context",
            json!({"entity_id": "v1.0/01", "structural_constraints": "ghost"}),
        ),
        ("06_context_no_arguments", "context", json!({})),
        (
            "07_context_entity_id_number",
            "context",
            json!({"entity_id": 42}),
        ),
    ]);
}

/// What the review cases read: no `@gsd/core` kind is testable, so its coverage summary is empty. The kinds of
/// `TestExtension::software()` instead: a chain `alpha - feat_login - beta - inv_session - delta`, where `alpha`,
/// `beta` and `inv_session` declare a verify obligation and `delta` none; no test report.
fn review_server() -> Served {
    TestProject::new()
        .file(
            "main.spec",
            r#"feature feat_login "Login" {
  problem "users cannot sign in"
}
behavior alpha "Alpha" {
  features [feat_login]
  contract "first"
  verify unit "alpha works"
}
behavior beta "Beta" {
  features   [feat_login]
  invariants [inv_session]
  contract   "second"
  verify unit "beta works"
}
invariant inv_session "Session" {
  guarantee "sessions expire"
  verify unit "sessions expire"
}
behavior delta "Delta" {
  invariants [inv_session]
  contract   "fourth"
}
"#,
        )
        .serve(&[TestExtension::software()])
}

#[test]
fn prompt_golden_review() {
    let mut server = review_server();
    let root = server.root().to_path_buf();
    for (name, arguments) in [
        ("08_review_whole_graph", json!({})),
        ("09_review_alpha", json!({"entity_id": "alpha"})),
        (
            "10_review_alpha_depth_number",
            json!({"entity_id": "alpha", "depth": 2}),
        ),
        (
            "11_review_alpha_depth_string",
            json!({"entity_id": "alpha", "depth": "2"}),
        ),
        ("12_review_ghost", json!({"entity_id": "ghost"})),
    ] {
        let reply = get(&mut server, "review", arguments);
        insta::assert_json_snapshot!(name, shape(&reply, &root));
    }
}

/// The review prompt reads no test report: a malformed one leaves its reply what it was (golden 09), coverage rows
/// included.
#[test]
fn a_malformed_report_changes_no_review_reply() {
    let mut server = review_server();
    let root = server.root().to_path_buf();
    let clean = get(&mut server, "review", json!({"entity_id": "alpha"}));
    let rows = &shape(&clean, &root)["payload"]["coverage_summary"];
    assert!(rows.as_array().is_some_and(|r| !r.is_empty()), "{clean}");
    std::fs::write(root.join("specforge-report.json"), "{not json").unwrap();
    let reply = get(&mut server, "review", json!({"entity_id": "alpha"}));
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(shape(&reply, &root), shape(&clean, &root));
}

#[test]
fn prompt_golden_trace() {
    pin(&[
        ("14_trace_alpha", "trace", json!({"entity_id": "v1.0/01"})),
        (
            "15_trace_plan",
            "trace",
            json!({"plan": agent_plan(&["v1.0/02", "ghost"])}),
        ),
        (
            "16_trace_plan_not_json",
            "trace",
            json!({"plan": "{not json"}),
        ),
        ("17_trace_no_arguments", "trace", json!({})),
        ("18_trace_ghost", "trace", json!({"entity_id": "ghost"})),
    ]);
}

#[test]
fn prompt_golden_explore() {
    pin(&[
        ("19_explore_no_arguments", "explore", json!({})),
        (
            "20_explore_alpha",
            "explore",
            json!({"entity_id": "v1.0/01"}),
        ),
        ("21_explore_kind_phase", "explore", json!({"kind": "phase"})),
        (
            "22_explore_alpha_kind_requirement",
            "explore",
            json!({"entity_id": "v1.0/01", "kind": "requirement"}),
        ),
        ("23_explore_ghost", "explore", json!({"entity_id": "ghost"})),
    ]);
}

#[test]
fn prompt_golden_infer() {
    pin(&[
        ("24_infer_overview", "infer", json!({})),
        (
            "25_infer_kind_requirement",
            "infer",
            json!({"scope": "kind:requirement"}),
        ),
        (
            "25_infer_kind_commit",
            "infer",
            json!({"scope": "kind:commit"}),
        ),
        (
            "26_infer_kind_capitalized",
            "infer",
            json!({"scope": "kind:Requirement"}),
        ),
        ("27_infer_kind_empty", "infer", json!({"scope": "kind:"})),
        (
            "28_infer_kind_unknown",
            "infer",
            json!({"scope": "kind:nope"}),
        ),
        (
            "29_infer_file_source",
            "infer",
            json!({"scope": "file:src/login.rs"}),
        ),
        (
            "30_infer_file_spec",
            "infer",
            json!({"scope": "file:main.spec"}),
        ),
        ("31_infer_file_empty", "infer", json!({"scope": "file:"})),
        ("32_infer_plan", "infer", json!({"scope": "plan"})),
        (
            "33_infer_plan_cursor_string",
            "infer",
            json!({"scope": "plan", "cursor": "50"}),
        ),
        ("34_infer_workflow", "infer", json!({"scope": "workflow"})),
    ]);
}

/// ADR 0397 D8: in the golden project, step 2 of the infer workflow names the kinds an agent infers from the codebase,
/// `requirement` among them, and none of `@gsd/core`'s workflow records, which declare `never_inferred`.
#[test]
fn the_infer_workflow_leaves_out_the_workflow_records() {
    let dir = project();
    let mut server = server(&dir);
    let reply = get(&mut server, "infer", json!({"scope": "workflow"}));
    let instruction = reply["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"));
    let line = instruction
        .lines()
        .find(|line| line.starts_with("2. Identify entities"))
        .unwrap_or_else(|| panic!("{instruction}"));
    // The names between backticks: every odd piece of the line split at them.
    let named: Vec<&str> = line.split('`').skip(1).step_by(2).collect();
    assert_eq!(named.len(), 34, "{line}");
    assert!(named.contains(&"requirement"), "{line}");
    for record in ["commit", "pause", "handoff", "uat_session", "plan_start"] {
        assert!(!named.contains(&record), "{record}: {line}");
    }
}

#[test]
fn prompt_golden_protocol_errors() {
    let dir = project();
    let mut server = server(&dir);
    let unknown = send(
        &mut server,
        "prompts/get",
        json!({"name": "specforge://prompts/nope"}),
    );
    insta::assert_json_snapshot!("35_unknown_prompt", shape(&unknown, dir.path()));
    let no_name = send(&mut server, "prompts/get", json!({"arguments": {}}));
    insta::assert_json_snapshot!("36_no_name", shape(&no_name, dir.path()));
    let not_an_object = send(
        &mut server,
        "prompts/get",
        json!({"name": "specforge://prompts/context", "arguments": "x"}),
    );
    insta::assert_json_snapshot!(
        "37_arguments_not_an_object",
        shape(&not_an_object, dir.path())
    );

    let mut fresh = McpServer::with_project_root(dir.path().to_path_buf());
    let uninitialized = send(
        &mut fresh,
        "prompts/get",
        json!({"name": "specforge://prompts/context", "arguments": {"entity_id": "v1.0/01"}}),
    );
    insta::assert_json_snapshot!("38_before_initialize", shape(&uninitialized, dir.path()));
}

#[test]
fn prompt_golden_events() {
    let dir = project();
    let mut server = server(&dir);
    get(&mut server, "context", json!({"entity_id": "v1.0/01"}));
    get(&mut server, "explore", json!({}));
    send(
        &mut server,
        "prompts/get",
        json!({"name": "specforge://prompts/nope"}),
    );
    let invoked = events(&server, "mcp_prompt_invoked");
    insta::assert_json_snapshot!("39_invocation_events", invoked);
}

#[specforge_test(requirement = "INVARIANT-067")]
fn context_constraint_naming_no_entity_is_the_e003_refusal() {
    let dir = project();
    let mut server = server(&dir);
    let reply = get(
        &mut server,
        "context",
        json!({"entity_id": "v1.0/01", "structural_constraints": "SESION-01"}),
    );
    let data = &reply["error"]["data"];
    assert_eq!(reply["error"]["code"], -32602, "{reply}");
    assert_eq!(data["code"], "entity_not_found", "{reply}");
    assert_eq!(data["argument"], "structural_constraints", "{reply}");
    assert_eq!(data["entity_id"], "SESION-01", "{reply}");
    assert_eq!(data["diagnostic"]["code"], "E003", "{reply}");
    assert_eq!(
        data["diagnostic"]["suggestion"], "did you mean 'SESSION-01'?",
        "{reply}"
    );
}
