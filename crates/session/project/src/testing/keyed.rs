//! An extension whose declaration holds a credential's shape in every place data is also shown (D-33(1)), served in
//! process: [`KEYED`] (`@t/keyed`, short name `k`) declares
//!
//! - the command `send` (`how`, one of [`KEY`] and `plain`, by default the key; `to`, by default a URL with user
//!   information), which answers the arguments it was sent, and the command `gate`, whose export fails with the key;
//! - the prompt `say` (`tone`, of the same two values and default, an attribution), its slash command, the agent
//!   `k-agent` and the skill `k-skill` (an attribution each), every body plain;
//! - the MCP tool `specforge.k.post`, whose input schema names a required property [`KEY_NAME`] and allows, defaults to
//!   and describes the key, and an MCP resource whose MIME type holds it.
//!
//! What a surface shows of them is masked; what a call is checked by and an export is sent is exact.

use serde_json::{Value, json};
use specforge_extension_sdk::DeclaredCategory;
use specforge_extension_sdk::prelude::{ContributionsBuilder, ExtensionMeta};
use specforge_wasm::testing::InProcessRuntime;

/// The extension's name.
pub const KEYED: &str = "@t/keyed";
/// A GitHub token the declaration quotes.
pub const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
/// A property's name shaped like a token: what a call names, exact wherever it is shown.
pub const KEY_NAME: &str = "ghp_NAMEDvUCsMehGAkWvj7FAc9QeWJKY40uvSw5";

/// The URL `to` is by default: its user information is a credential.
pub fn keyed_url() -> String {
    format!("https://bot:{KEY}@hooks.test/in")
}

fn attribution() -> Value {
    json!({
        "upstream": format!("https://bot:{KEY}@git.test/up"), "path": format!("agents/{KEY}.md"),
        "version": format!("1.0 {KEY}"), "license": format!("MIT {KEY}"), "copyright": format!("(c) {KEY}"),
    })
}

fn surfaces() -> Value {
    json!([{
        "commands": [
            {"id": "send", "title": "Send", "description": "Send a message", "export": "cmd__send", "args": [
                {"name": "how", "arg_type": {"enum": {"values": [KEY, "plain"]}}, "default_value": KEY,
                 "description": "How it is sent"},
                {"name": "to", "arg_type": "string", "default_value": keyed_url()},
            ]},
            {"id": "gate", "title": "Gate", "description": "Fail", "export": "cmd__gate", "args": []},
        ],
        "mcp_tools": [{
            "name": "specforge.k.post", "description": "Post a message", "export": "mcp__post",
            "input_schema": {"type": "object", "required": [KEY_NAME], "properties": {
                KEY_NAME: {"type": "string", "enum": [KEY, "plain"], "default": KEY,
                           "description": format!("one of {KEY}\nor plain")},
            }},
            "output_schema": {"type": "object", "properties": {"sent": {"const": KEY}}},
        }],
        "mcp_resources": [{
            "uri_template": "specforge://ext/k/log", "name": "k-log", "export": "mcp__log",
            "mime_type": format!("text/plain; token={KEY}"),
        }],
        "prompts": [{
            "id": "say", "title": "Say", "description": "Say it", "export": "prompt__say",
            "args": [{"name": "tone", "field_type": "enum", "enum_values": [KEY, "plain"], "default": KEY}],
            "attribution": attribution(),
        }],
        "slash_commands": [{"prompt": "say", "tools": ["read"], "attribution": attribution()}],
        "agents": [{"id": "k-agent", "description": "Sends", "tools": ["read"], "attribution": attribution()}],
        "skills": [{"id": "k-skill", "description": "Sends", "tools": ["read"], "attribution": attribution()}],
    }])
}

fn keyed() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some("k".into()),
        ..ExtensionMeta::new(KEYED, "1.0.0")
    });
    c.raw_category(DeclaredCategory::Surfaces, surfaces());
    c
}

fn handle(export: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
    let input: Value = serde_json::from_slice(input).unwrap_or(Value::Null);
    let answer = match export {
        "cmd__send" => json!({"exit_code": 0, "stdout": input["args"].to_string(), "stderr": ""}),
        "cmd__gate" => return Some(Err(format!("no answer from {}", keyed_url()))),
        "mcp__post" => json!({"sent": input[KEY_NAME] == KEY}),
        "mcp__log" => {
            json!({"content": "sent", "mime_type": format!("text/plain; token={KEY}")})
        }
        "render__" => json!({"body": "# Send\n"}),
        "prompt__say" => {
            let exact = input["args"]["tone"] == KEY;
            json!({"messages": [{"role": "user", "text": format!("said {exact}")}]})
        }
        _ => return None,
    };
    Some(Ok(answer.to_string().into_bytes()))
}

/// The runtime serving [`KEYED`].
pub fn keyed_runtime() -> InProcessRuntime {
    InProcessRuntime::new().with_handler(keyed, handle)
}
