//! What a list says of an extension's declared data is masked, and what a call is checked by is exact (D-33(1)): the
//! allowed values and defaults of `tools/list` and `prompts/list`, and the MIME type of `resources/list` and of a read.
//! A property's name stays exact: a call names it. The fixture is [`KEYED`].

use serde_json::{Value, json};
use specforge_mcp::testing::{Served, rpc};
use specforge_project::SharedRuntime;
use specforge_project::testing::{KEY, KEY_NAME, KEYED, TestProject, keyed_runtime};
use std::sync::Arc;

fn served() -> Served {
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[KEYED]);
    Served::initialized_in_with(
        project,
        Arc::new(keyed_runtime()) as SharedRuntime,
        json!({"protocolVersion": "2025-06-18"}),
    )
}

/// The item of `list` whose `name` is `name`.
fn named<'a>(list: &'a Value, name: &str) -> &'a Value {
    list.as_array()
        .and_then(|items| items.iter().find(|item| item["name"] == name))
        .unwrap_or_else(|| panic!("no {name}: {list}"))
}

#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_tool_s_schemas_are_listed_masked_but_for_the_names_a_call_uses() {
    let mut served = served();
    let listed = rpc::call(&mut served, "tools/list", json!({}));
    assert!(!listed.to_string().contains(KEY), "{listed}");
    let tools = &listed["result"]["tools"];

    let post = named(tools, "specforge.k.post");
    let input = &post["inputSchema"];
    assert_eq!(input["required"], json!([KEY_NAME]), "{post}");
    let property = &input["properties"][KEY_NAME];
    assert_eq!(property["enum"], json!(["‹masked›", "plain"]), "{post}");
    assert_eq!(property["default"], "‹masked›", "{post}");
    assert_eq!(
        property["description"], "one of ‹masked›\\u{a}or plain",
        "{post}"
    );
    assert_eq!(
        post["outputSchema"]["properties"]["sent"]["const"], "‹masked›",
        "{post}"
    );

    let send = &named(tools, "specforge.k.send")["inputSchema"]["properties"];
    assert_eq!(send["how"]["enum"], json!(["‹masked›", "plain"]), "{send}");
    assert_eq!(send["how"]["default"], "‹masked›", "{send}");
    assert_eq!(
        send["to"]["default"], "https://‹masked›@hooks.test/in",
        "{send}"
    );
}

/// A call is checked by the schema as declared, and a command is sent its default as declared.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_call_is_checked_by_the_declared_values_and_not_by_what_a_list_shows() {
    let mut served = served();
    let shown = served.call_tool("specforge.k.post", json!({KEY_NAME: "‹masked›"}));
    assert_eq!(shown["result"]["isError"], true, "{shown}");
    assert!(!shown.to_string().contains(KEY), "{shown}");
    let sent = served.call_tool("specforge.k.send", json!({}));
    assert_eq!(sent["result"]["isError"], false, "{sent}");
    assert!(!sent.to_string().contains(KEY), "{sent}");
}

#[specforge_test_macros::test(requirement = "FEATURE-071")]
fn a_prompt_s_arguments_are_listed_masked_and_its_export_is_sent_the_default_exact() {
    let mut served = served();
    let listed = rpc::call(&mut served, "prompts/list", json!({}));
    assert!(!listed.to_string().contains(KEY), "{listed}");
    let say = named(&listed["result"]["prompts"], "specforge.k.say");
    assert_eq!(
        say["arguments"][0]["description"], "(enum: ‹masked›, plain)",
        "{say}"
    );
    let got = rpc::call(
        &mut served,
        "prompts/get",
        json!({"name": "specforge.k.say"}),
    );
    assert_eq!(
        got["result"]["messages"][0]["content"]["text"], "said true",
        "{got}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_resource_s_mime_type_is_masked_where_it_is_listed_and_read() {
    let mut served = served();
    let listed = rpc::call(&mut served, "resources/list", json!({}));
    assert!(!listed.to_string().contains(KEY), "{listed}");
    let log = named(&listed["result"]["resources"], "k-log");
    assert_eq!(log["mimeType"], "text/plain; token=‹masked›", "{log}");
    let read = rpc::call(
        &mut served,
        "resources/read",
        json!({"uri": "specforge://ext/k/log"}),
    );
    let content = &read["result"]["contents"][0];
    assert_eq!(content["mimeType"], "text/plain; token=‹masked›", "{read}");
    assert_eq!(content["text"], "sent", "{read}");
}
