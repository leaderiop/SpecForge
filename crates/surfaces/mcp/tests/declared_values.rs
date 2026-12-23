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
