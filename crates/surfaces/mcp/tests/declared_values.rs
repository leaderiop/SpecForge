//! What an extension declares as a value reaches its export as it was declared (D-34(1)): a two-line default, an
//! allowed value with a tab in it, a prompt argument's default. Before, each line break arrived as `\u{a}`. What a
//! list shows of them is one line, and names no other value.

use std::sync::Arc;

use serde_json::{Value, json};
use specforge_extension_sdk::DeclaredCategory;
use specforge_extension_sdk::prelude::{ContributionsBuilder, ExtensionMeta};
use specforge_mcp::testing::{Served, rpc};
use specforge_project::SharedRuntime;
use specforge_project::testing::TestProject;
use specforge_wasm::testing::InProcessRuntime;

const EXT: &str = "@t/lines";
const TWO_LINES: &str = "first\nsecond";
const TABBED: &str = "a\tb";

fn lines() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some("l".into()),
        ..ExtensionMeta::new(EXT, "1.0.0")
    });
    c.raw_category(
        DeclaredCategory::Surfaces,
        json!([{
            "commands": [{"id": "send", "title": "Send", "description": "Send a message", "export": "cmd__send",
                "args": [{"name": "text", "arg_type": "string", "default_value": TWO_LINES},
                         {"name": "how", "arg_type": {"enum": {"values": [TABBED, "plain"]}}, "default_value": TABBED}]}],
            "prompts": [{"id": "say", "title": "Say", "description": "Say it", "export": "prompt__say",
                "args": [{"name": "text", "field_type": "string", "default": TWO_LINES},
                         {"name": "how", "field_type": "enum", "enum_values": [TABBED, "plain"], "default": TABBED}]}],
        }]),
    );
    c
}

/// Each export answers the arguments it was sent.
fn handle(export: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
    let input: Value = serde_json::from_slice(input).unwrap_or(Value::Null);
    let said = input["args"].to_string();
    let answer = match export {
        "cmd__send" => json!({"exit_code": 0, "stdout": said, "stderr": ""}),
        "prompt__say" => json!({"messages": [{"role": "user", "text": said}]}),
        _ => return None,
    };
    Some(Ok(answer.to_string().into_bytes()))
}

#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_declared_value_reaches_its_export_as_it_was_declared() {
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[EXT]);
    let runtime = Arc::new(InProcessRuntime::new().with_handler(lines, handle));
    let mut served = Served::initialized_in_with(
        project,
        Arc::clone(&runtime) as SharedRuntime,
        json!({"protocolVersion": "2025-06-18"}),
    );
    let exact = json!({"how": TABBED, "text": TWO_LINES});
    let sent = |export: &str| {
        let calls = runtime.calls();
        let call = calls.iter().rev().find(|call| call.export == export);
        call.unwrap_or_else(|| panic!("no {export}")).input["args"].clone()
    };

    let answered = served.call_tool("specforge.l.send", json!({}));
    assert_eq!(answered["result"]["isError"], false, "{answered}");
    assert_eq!(sent("cmd__send"), exact);
    // A caller that names the value names it as it is.
    let answered = served.call_tool("specforge.l.send", json!({"how": TABBED}));
    assert_eq!(answered["result"]["isError"], false, "{answered}");
    let refused = served.call_tool("specforge.l.send", json!({"how": "a\\tb"}));
    assert_eq!(refused["result"]["isError"], true, "{refused}");

    let got = rpc::call(
        &mut served,
        "prompts/get",
        json!({"name": "specforge.l.say"}),
    );
    assert!(got["error"].is_null(), "{got}");
    assert_eq!(sent("prompt__say"), exact);

    for list in ["tools/list", "prompts/list"] {
        let listed = rpc::call(&mut served, list, json!({})).to_string();
        assert!(!listed.contains(r"a\tb"), "{listed}");
        assert!(listed.contains(r"a\\tb"), "{listed}");
    }
}

/// Two allowed values that read as credentials: a list shows both masked, no call can send either, and each refusal that
/// names them says so (D-35(12)).
fn keyed() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some("l".into()),
        ..ExtensionMeta::new(EXT, "1.0.0")
    });
    let values = json!([ID, OTHER, "plain"]);
    c.raw_category(
        DeclaredCategory::Surfaces,
        json!([{
            "commands": [{"id": "send", "title": "Send", "description": "Send a message", "export": "cmd__send",
                "args": [{"name": "how", "arg_type": {"enum": {"values": values}}},
                         {"name": "size", "arg_type": "integer"}]}],
            "prompts": [{"id": "say", "title": "Say", "description": "Say it", "export": "prompt__say",
                "args": [{"name": "how", "field_type": "enum", "enum_values": values}]}],
            "mcp_tools": [{"name": "specforge.l.find", "description": "Find", "export": "mcp__find",
                "input_schema": {"type": "object", "properties": {"how": {"enum": values}}}}],
        }]),
    );
    c
}

#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_refusal_says_that_a_value_shown_masked_cannot_be_sent() {
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[EXT]);
    let runtime = Arc::new(InProcessRuntime::new().with_handler(keyed, handle));
    let mut served = Served::initialized_in_with(
        project,
        runtime as SharedRuntime,
        json!({"protocolVersion": "2025-06-18"}),
    );
    const SAID: &str =
        "a value shown as ‹masked› reads as a credential: it cannot be sent as shown";
    for shown in ["‹masked›", "‹masked› (2)"] {
        for tool in ["specforge.l.send", "specforge.l.find"] {
            let refused = served.call_tool(tool, json!({"how": shown}));
            assert_eq!(refused["result"]["isError"], true, "{refused}");
            assert!(refused.to_string().contains(SAID), "{tool}: {refused}");
        }
        let refused = rpc::call(
            &mut served,
            "prompts/get",
            json!({"name": "specforge.l.say", "arguments": {"how": shown}}),
        );
        assert!(refused["error"].to_string().contains(SAID), "{refused}");
    }
    // A refusal that names no such value says nothing of one.
    let refused = served.call_tool("specforge.l.send", json!({"size": "big"}));
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert!(!refused.to_string().contains("as shown"), "{refused}");
}

/// A token-shaped id a tool's output schema lists, and one it does not.
const ID: &str = "AKIASTORE00000000001";
const OTHER: &str = "AKIAOTHER00000000001";

fn listed() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some("l".into()),
        ..ExtensionMeta::new(EXT, "1.0.0")
    });
    let id = json!({"type": "string", "enum": [ID, "N2"]});
    let pair = json!({"type": "array", "uniqueItems": true, "items": {"type": "string"}});
    c.raw_category(
        DeclaredCategory::Surfaces,
        json!([{"mcp_tools": [{
            "name": "specforge.l.find", "description": "Find", "export": "mcp__find",
            "input_schema": {"type": "object", "properties": {"id": {"type": "string"}}},
            "output_schema": {"type": "object", "required": ["id"], "properties": {"id": id, "pair": pair}},
        }, {
            "name": "specforge.l.say", "description": "Say", "export": "mcp__say",
            "input_schema": {"type": "object", "properties": {}},
        }]}]),
    );
    c
}

/// An answer is judged as the guest wrote it, then written for a model (D-34(4)): before, the mask of an id the schema
/// lists was no longer one of them, and the tool always failed.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn an_answer_is_judged_by_its_schema_as_the_guest_wrote_it() {
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[EXT]);
    let runtime = InProcessRuntime::new().with_handler(listed, |_, input| {
        let input: Value = serde_json::from_slice(input).unwrap_or(Value::Null);
        let answer = json!({"id": input["id"], "pair": [ID, OTHER]});
        Some(Ok(answer.to_string().into_bytes()))
    });
    let mut served = Served::initialized_in_with(
        project,
        Arc::new(runtime) as SharedRuntime,
        json!({"protocolVersion": "2025-06-18"}),
    );
    let answered = served.call_tool("specforge.l.find", json!({"id": ID}));
    assert_eq!(answered["result"]["isError"], false, "{answered}");
    assert_eq!(
        answered["result"]["structuredContent"]["id"], "‹masked›",
        "{answered}"
    );
    let refused = served.call_tool("specforge.l.find", json!({"id": OTHER}));
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    let said = refused.to_string();
    assert!(said.contains("schema_mismatch"), "{said}");
    assert!(!said.contains(OTHER) && !said.contains(ID), "{said}");
}

/// The name a client asks for is quoted through the display door in every JSON-RPC error (D-34(10)).
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn an_unknown_name_is_quoted_through_the_display_door() {
    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz\u{202e}\nx";
    const SHOWN: &str = "‹masked›\\u{202e}\\nx";
    let project = TestProject::new().config(|c| c["name"] = "p".into());
    let mut served = Served::initialized_in_with(
        project,
        Arc::new(InProcessRuntime::new()) as SharedRuntime,
        json!({"protocolVersion": "2025-06-18"}),
    );
    for (method, params, said) in [
        (KEY, json!({}), format!("Method not found: {SHOWN}")),
        (
            "tools/call",
            json!({"name": KEY, "arguments": {}}),
            format!("Unknown tool: {SHOWN}"),
        ),
        (
            "prompts/get",
            json!({"name": KEY}),
            format!("Unknown prompt: {SHOWN}"),
        ),
        (
            "resources/read",
            json!({"uri": KEY}),
            format!("Unknown resource URI: {SHOWN}"),
        ),
    ] {
        let error = rpc::call(&mut served, method, params)["error"].clone();
        assert_eq!(error["message"], said, "{error}");
        assert!(!error.to_string().contains("ghp_"), "{error}");
    }
    // A stateless request names its revision.
    let asked = rpc::call(
        &mut served,
        "tools/list",
        json!({"_meta": {
            "io.modelcontextprotocol/protocolVersion": KEY,
            "io.modelcontextprotocol/clientCapabilities": {},
        }}),
    );
    assert!(!asked.to_string().contains("ghp_"), "{asked}");
}

/// An id another extension's collector derived, and one inside a scope, are ids the graph holds: exact in an answer. A
/// scoped entity's own name alone is no id of it.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn an_id_another_extension_derived_and_a_scoped_one_are_exact_in_an_answer() {
    use specforge_project::testing::{
        ITEM_EXTENSIONS, SCOPED_EXTENSION, item, items_over, scoped_extension, stored_items,
    };
    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    let derived = format!("rust:p::{KEY}");
    let scoped = format!("m1/{KEY}");
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[
            EXT,
            ITEM_EXTENSIONS[0],
            ITEM_EXTENSIONS[1],
            SCOPED_EXTENSION,
        ])
        .file(
            "spec/a.spec",
            format!("milestone m1 \"M\" {{\n}}\n\nphase {KEY} \"P\" {{\n  milestone m1\n}}\n"),
        );
    let fact = item(&derived, "src/lib.rs", 1, "function", "public", "run");
    stored_items(project.root(), "rust-source", vec![fact]);
    let answer =
        json!({"derived": derived, "scoped": scoped, "alone": KEY, "none": format!("m2/{KEY}")});
    let runtime = items_over(
        InProcessRuntime::new()
            .with_handler(listed, |_, input| Some(Ok(input.to_vec())))
            .with(scoped_extension),
    );
    let mut served = Served::initialized_in_with(
        project,
        Arc::new(runtime) as SharedRuntime,
        json!({"protocolVersion": "2025-06-18"}),
    );
    let ids = served.call_tool("specforge.query", json!({}));
    let answered = served.call_tool("specforge.l.say", answer);
    let shown = &answered["result"]["structuredContent"];
    assert_eq!(shown["derived"], derived, "{answered} {ids}");
    assert_eq!(shown["scoped"], scoped, "{answered} {ids}");
    assert_eq!(shown["alone"], "‹masked›", "{answered}");
    assert_eq!(shown["none"], "m2/‹masked›", "{answered}");
}
