//! What a model reads of an extension's answer is what was checked (D-30): a JSON text a guest answers (a resource's
//! content, a prompt's message, a command's output) is written from its parsed value, never as the guest's text, so a
//! member the text repeats (which the parse drops) reaches no model; and an object's key is read as a string value is
//! (the owner's "Keys like values"): masked, unless it is exactly an entity id the project holds.

use crate::fake_extension::{FakeExtension, cmds_project};
use serde_json::{Value, json};
use specforge_mcp::testing::{Served, rpc};
use specforge_project::SharedRuntime;
use specforge_project::testing::{CORE, GsdPrompts, TestProject, gsd_prompts_sources};
use specforge_wasm::WasmCallResult;
use std::sync::Arc;

/// A GitHub token a guest's text quotes.
const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
/// An entity id shaped like a token: what a later call names, exact to a model.
const ID: &str = "ghp_IDENT4vUCsMehGAkWvj7FAc9QeWJKY40uvSw";

/// A guest's JSON text whose first `title` holds the key and whose second, the one the parse keeps, does not.
fn repeated() -> String {
    format!(r#"{{"title":"Bar {KEY}","title":"Bar"}}"#)
}

/// `reply`, whole, holds no key.
fn holds_no_key(what: &str, reply: &Value) {
    let text = reply.to_string();
    assert!(!text.contains(KEY), "{what}: the key whole: {text}");
}

/// A server over `project` whose extensions run in `ext`.
fn served(project: TestProject, ext: &Arc<FakeExtension>) -> Served {
    Served::initialized_in_with(
        project,
        ext.runtime() as SharedRuntime,
        json!({"protocolVersion": "2025-06-18"}),
    )
}

/// A resource's content and a command's output (beside its stderr, so it is text) that repeat a member holding a key:
/// the model reads the value the parse kept, no key.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_member_a_guest_s_text_repeats_reaches_no_model() {
    let ext = Arc::new(
        FakeExtension::new()
            .with_output(
                "mcp__summary",
                json!({"content": repeated(), "mime_type": "application/json"}),
            )
            .with_output(
                "cmd__report",
                json!({"exit_code": 0, "stdout": repeated(), "stderr": "done"}),
            ),
    );
    let mut served = served(cmds_project(), &ext);
    let read = rpc::call(
        &mut served,
        "resources/read",
        json!({"uri": "specforge://ext/cmds/summary"}),
    );
    holds_no_key("resource", &read);
    let content = read["result"]["contents"][0]["text"].as_str().unwrap();
    assert_eq!(content, r#"{"title":"Bar"}"#, "{read}");
    let ran = served.call_tool("specforge.cmds.report", json!({"style": "md"}));
    holds_no_key("command", &ran);
    assert_eq!(rpc::tool_text(&ran), r#"{"title":"Bar"}"#, "{ran}");
}

/// A prompt's message that repeats a member holding a key: the model reads the value the parse kept.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_member_a_prompt_message_repeats_reaches_no_model() {
    let answer = json!({"messages": [{"role": "user", "text": repeated()}]});
    let fixture = GsdPrompts::new().answering(
        CORE,
        "prompt__plan_phase",
        WasmCallResult::Ok(answer.to_string().into_bytes()),
    );
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[CORE]);
    for (path, text) in gsd_prompts_sources("fine", "ok") {
        project.write(path, text);
    }
    let runtime: SharedRuntime = Arc::new(fixture.runtime());
    let mut served = Served::initialized_in_with(project, runtime, json!({}));
    let got = rpc::call(
        &mut served,
        "prompts/get",
        json!({"name": "specforge.t.plan_phase", "arguments": {"phase": "03"}}),
    );
    holds_no_key("prompt", &got);
    assert_eq!(
        got["result"]["messages"][0]["content"]["text"], r#"{"title":"Bar"}"#,
        "{got}"
    );
}

/// A prompt's message is read whole and typed prose at the runtime, never masked when it is decoded (D-31), so the
/// model reads it through `Held`: a held entity id exact as a value and as a key, every key masked, and two keys the
/// mask writes alike kept apart, in `prompts/get` and in `specforge.prompt`. The text is the `@dup/ext` sweep's
/// `prompt__keyed`, which read `{"see":{"‹masked› ‹masked›":3},"‹masked›":1}` (the id masked at decode, and with it a
/// member lost), with a second key and the id as a value added.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_prompt_message_keeps_a_held_id_exact_and_each_key_apart() {
    let other = format!("ghp_KEY2{}", &KEY[8..]);
    let text =
        json!({KEY: 1, ID: 2, "see": {format!("{ID} {KEY}"): 3}, other.as_str(): 4, "by": ID})
            .to_string();
    let answer = json!({"messages": [{"role": "user", "text": text}]});
    let fixture = GsdPrompts::new().answering(
        CORE,
        "prompt__plan_phase",
        WasmCallResult::Ok(answer.to_string().into_bytes()),
    );
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[CORE])
        .file("k.spec", format!("milestone {ID} \"K\" {{}}\n"));
    for (path, text) in gsd_prompts_sources("fine", "ok") {
        project.write(path, text);
    }
    let runtime: SharedRuntime = Arc::new(fixture.runtime());
    let mut served = Served::initialized_in_with(project, runtime, json!({}));
    // Keys in order: the id (exact), the second key, then the first, each masked and the later numbered.
    let shown =
        json!({ID: 2, "‹masked›": 4, "‹masked› (2)": 1, "see": {"‹masked› ‹masked›": 3}, "by": ID});
    let got = rpc::call(
        &mut served,
        "prompts/get",
        json!({"name": "specforge.t.plan_phase", "arguments": {"phase": "03"}}),
    );
    holds_no_key("prompt", &got);
    let read = got["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert_eq!(serde_json::from_str::<Value>(read).unwrap(), shown, "{got}");
    let tool = served.call_tool(
        "specforge.prompt",
        json!({"name": "specforge.t.plan_phase", "arguments": {"phase": "03"}}),
    );
    holds_no_key("specforge.prompt", &tool);
    let read = tool["result"]["structuredContent"]["messages"][0]["text"]
        .as_str()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(read).unwrap(),
        shown,
        "{tool}"
    );
}

/// An object's key is read as a string value is: a key a guest writes is masked, unless it is exactly an entity id
/// the project holds, which stays exact; in the structured reply and in its text alike.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_model_reads_a_guest_s_key_as_a_value_but_an_id_exact() {
    let answer = json!({KEY: 1, ID: 2, "see": {format!("{ID} {KEY}"): 3}});
    let ext = Arc::new(
        FakeExtension::new()
            .with_testable_kind("check")
            .with_output(
                "cmd__report",
                json!({"exit_code": 0, "stdout": answer.to_string(), "stderr": ""}),
            )
            .with_output(
                "mcp__summary",
                json!({"content": answer.to_string(), "mime_type": "application/json"}),
            ),
    );
    let project = cmds_project().file("main.spec", format!("check {ID} \"A\" {{\n}}\n"));
    let mut served = served(project, &ext);
    let shown = json!({"‹masked›": 1, ID: 2, "see": {"‹masked› ‹masked›": 3}});
    let ran = served.call_tool("specforge.cmds.report", json!({"style": "json"}));
    holds_no_key("command", &ran);
    assert_eq!(ran["result"]["structuredContent"], shown, "{ran}");
    assert_eq!(rpc::tool_json(&ran), shown, "{ran}");
    let read = rpc::call(
        &mut served,
        "resources/read",
        json!({"uri": "specforge://ext/cmds/summary"}),
    );
    holds_no_key("resource", &read);
    let content = read["result"]["contents"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(content).unwrap(),
        shown,
        "{read}"
    );
}

/// A resource's content and a command's text output keep each number's own text (D-32(5)): what the guest wrote is
/// what a model reads, beside a key the door masks.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_model_reads_a_guest_s_numbers_as_written() {
    let text =
        format!(r#"{{"big":123456789012345678901234567890,"f":1.10,"e":1e3,"neg0":-0,"{KEY}":1}}"#);
    let kept = r#"{"big":123456789012345678901234567890,"e":1e3,"f":1.10,"‹masked›":1,"neg0":-0}"#;
    let ext = Arc::new(
        FakeExtension::new()
            .with_output(
                "mcp__summary",
                json!({"content": text, "mime_type": "application/json"}),
            )
            .with_output(
                "cmd__report",
                json!({"exit_code": 0, "stdout": text, "stderr": "done"}),
            ),
    );
    let mut served = served(cmds_project(), &ext);
    let read = rpc::call(
        &mut served,
        "resources/read",
        json!({"uri": "specforge://ext/cmds/summary"}),
    );
    holds_no_key("resource", &read);
    assert_eq!(read["result"]["contents"][0]["text"], kept, "{read}");
    let ran = served.call_tool("specforge.cmds.report", json!({"style": "md"}));
    holds_no_key("command", &ran);
    assert_eq!(rpc::tool_text(&ran), kept, "{ran}");
}

/// A tool whose answer no schema closes.
fn free_tool() -> Value {
    json!({"name": "specforge.cmds.free", "description": "Any answer", "export": "mcp__free",
           "input_schema": {"type": "object"}})
}

/// The reply to a call of `tool`, as the line the client reads.
fn line(served: &mut Served, tool: &str) -> String {
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": {"style": "json"}}});
    served.handle_message(&request.to_string()).unwrap()
}

/// A tool's answer and a command's JSON stdout, with a stderr or without one, keep each number's own text (D-33(2)), in
/// the text and in `structuredContent`; and an object that imitates serde_json's private key for a raw value is the
/// object the guest wrote.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_model_reads_every_answer_s_numbers_as_written_wherever_they_are() {
    let text = r#"{"big":123456789012345678901234567890,"f":1.10,"e":1e3,"neg0":-0,"far":[1e999,-1e-999,18446744073709551616],"raw":{"$serde_json::private::RawValue":"{\"a\":1}"}}"#;
    let kept = r#"{"big":123456789012345678901234567890,"e":1e3,"f":1.10,"far":[1e999,-1e-999,18446744073709551616],"neg0":-0,"raw":{"$serde_json::private::RawValue":"{\"a\":1}"}}"#;
    let quoted = serde_json::to_string(kept).unwrap();
    let tool = free_tool();
    let ran = |stderr: &str| json!({"exit_code": 0, "stdout": text, "stderr": stderr}).to_string();
    for (stderr, structured) in [("", true), ("done", false)] {
        let ext = Arc::new(
            FakeExtension::new()
                .with_tool(tool.clone())
                .with_text_output("mcp__free", text)
                .with_text_output("cmd__report", &ran(stderr)),
        );
        let mut served = served(cmds_project(), &ext);
        for (name, structured) in [
            ("specforge.cmds.free", true),
            ("specforge.cmds.report", structured),
        ] {
            let line = line(&mut served, name);
            assert!(
                line.contains(&format!("\"text\":{quoted}")),
                "{name}: {line}"
            );
            assert_eq!(
                line.contains(&format!("\"structuredContent\":{kept}")),
                structured,
                "{name}: {line}"
            );
        }
    }
}

/// A client's object that imitates serde_json's private key for a raw value is an ordinary object (D-34(12)): as a
/// tool's arguments it reaches the guest as it was sent, and a whole message in its shape is no request. Before, the
/// guest got the object the key's text spells, and the message was answered.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_client_s_object_is_the_one_it_sent_whatever_its_key() {
    let ext = Arc::new(
        FakeExtension::new()
            .with_tool(free_tool())
            .with_output("mcp__free", json!({})),
    );
    let mut served = served(cmds_project(), &ext);
    let inner = r#"{"$serde_json::private::RawValue":"{\"text\":\"spliced\"}"}"#;
    let request = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"specforge.cmds.free","arguments":{inner}}}}}"#
    );
    served.handle_message(&request).expect("a reply");
    let calls = ext.calls();
    let (_, _, sent) = calls
        .iter()
        .find(|(_, export, _)| export == "mcp__free")
        .expect("the tool ran");
    assert_eq!(
        sent["$serde_json::private::RawValue"], r#"{"text":"spliced"}"#,
        "{sent}"
    );
    assert_eq!(sent.get("text"), None, "{sent}");

    let ping = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
    let wrapped = json!({ "$serde_json::private::RawValue": ping }).to_string();
    let reply: Value =
        serde_json::from_str(&served.handle_message(&wrapped).expect("a reply")).unwrap();
    assert_eq!(reply["error"]["code"], -32600, "{reply}");
}

/// An answer nested deeper than serde_json reads is never read deeper (D-33(2)): a text is prose, its keys masked, a
/// tool's is refused as no JSON value, and the server answers the next call. Before, `"[" * 10000` in a resource's text
/// ended the server's process.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn an_answer_nested_past_every_reader_is_prose_and_the_server_lives() {
    let tool = free_tool();
    for levels in [129, 100_000] {
        for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
            let text = format!("{}\"{KEY}\"{}", open.repeat(levels), close.repeat(levels));
            let shown = text.replace(KEY, "‹masked›");
            let ext = Arc::new(
                FakeExtension::new()
                    .with_tool(tool.clone())
                    .with_text_output("mcp__free", &text)
                    .with_output(
                        "mcp__summary",
                        json!({"content": text, "mime_type": "application/json"}),
                    )
                    .with_output(
                        "cmd__report",
                        json!({"exit_code": 0, "stdout": text, "stderr": ""}),
                    ),
            );
            let mut served = served(cmds_project(), &ext);
            let read = rpc::call(
                &mut served,
                "resources/read",
                json!({"uri": "specforge://ext/cmds/summary"}),
            );
            let content = &read["result"]["contents"][0]["text"];
            assert!(*content == shown, "{levels} {open}");
            let ran = served.call_tool("specforge.cmds.report", json!({"style": "json"}));
            assert!(rpc::tool_text(&ran) == shown, "{levels} {open}");
            let answered = served.call_tool("specforge.cmds.free", json!({}));
            assert_eq!(answered["result"]["isError"], true);
            let refused = rpc::tool_text(&answered);
            assert!(
                refused.contains("E028") && !refused.contains(KEY),
                "{refused}"
            );
        }
    }
}
