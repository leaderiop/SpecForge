//! `specforge.collect` runs commands on the server's machine (ADR 0125): a scripted one here, so no test
//! spawns a process or reads the developer's consent store.

use crate::support::*;
use serde_json::json;
use specforge_mcp::McpServer;
use specforge_ops::analysis::collect::{CollectorMachine, RunnerOutput};
use specforge_ops::testing::{ScriptedMachine, ScriptedRun};
use specforge_test::prelude::*;
use std::sync::Arc;

/// A Rust crate `@rust/test` collects with its real peers, serving as the server's own project.
fn project() -> TestProject {
    TestProject::new()
        .enabling(&["@code/core", "@rust/cargo", "@rust/source", "@rust/test"])
        .file(
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .file("src/lib.rs", "")
}

#[specforge_test(requirement = "FEATURE-070")]
fn collect_runs_a_command_the_user_approved() {
    // nextest's JUnit report of one passing test, written where the run puts it.
    let machine = Arc::new(ScriptedMachine::new().answering(ScriptedRun {
        files: vec![(
                "".into(),
                r#"<testsuites><testsuite name="demo" tests="1"><testcase name="tests::works" classname="demo"/></testsuite></testsuites>"#
                    .to_string(),
            )],
        exit_code: Some(0),
        ..ScriptedRun::default()
    }));
    let server = McpServer::new()
        .with_collector_machine(Arc::clone(&machine) as Arc<dyn CollectorMachine>)
        .with_consent(Arc::new(
            specforge_effects::testing::MemoryConsent::approving_everything(),
        ));
    let mut served = Served::over(project(), server);

    let resp = call_tool(
        &mut served,
        "specforge.collect",
        json!({"run": true, "runner": "rust-test"}),
    );

    let result = tool_json(&resp);
    let runner = &result["runners"][0];
    assert_eq!(runner["extension"], "@rust/test", "{result}");
    assert_eq!(runner["ran"], true, "{result}");
    assert_eq!(runner["exit_code"], 0, "{result}");
    assert_eq!(runner["files"], 1, "{result}");
    assert!(runner["facts"].as_u64() > Some(0), "{result}");
    assert_eq!(machine.runs().len(), 1);
    assert_eq!(machine.runs()[0].output, RunnerOutput::Discard);
}

#[test]
fn collect_asks_nobody_and_runs_nothing_unapproved() {
    // The served harness's default machine: nothing approved, whatever is in the developer's home.
    let mut served = Served::initialized(project());

    let resp = call_tool(&mut served, "specforge.collect", json!({"run": true}));

    let error = crate::tool_errors::mcp_error(&resp);
    assert_eq!(error["diagnostic"]["code"], "E059", "{error}");
}

#[test]
fn a_filter_for_a_collector_declaring_none_names_the_filter_argument() {
    let machine = Arc::new(ScriptedMachine::new());
    let server = McpServer::new()
        .with_collector_machine(Arc::clone(&machine) as Arc<dyn CollectorMachine>)
        .with_consent(Arc::new(
            specforge_effects::testing::MemoryConsent::approving_everything(),
        ));
    let mut served = Served::over(project(), server);

    let resp = call_tool(
        &mut served,
        "specforge.collect",
        json!({"run": true, "runner": "rust-source", "filter": "api"}),
    );

    let error = crate::tool_errors::mcp_error(&resp);
    assert_eq!(error["diagnostic"]["code"], "E058", "{error}");
    assert_eq!(error["argument"], "filter", "{error}");
    let message = error["diagnostic"]["message"].as_str().unwrap();
    assert!(
        message.contains("'rust-source' of @rust/source declares no filter"),
        "{message}"
    );
    assert!(machine.runs().is_empty());
}

#[test]
fn the_collect_tool_passes_its_filter() {
    let machine = Arc::new(ScriptedMachine::new().answering(ScriptedRun {
        files: vec![(
                "".into(),
                "<testsuites><testsuite name=\"demo\" tests=\"0\"></testsuite></testsuites>"
                    .to_string(),
            )],
        exit_code: Some(0),
        ..ScriptedRun::default()
    }));
    let server = McpServer::new()
        .with_collector_machine(Arc::clone(&machine) as Arc<dyn CollectorMachine>)
        .with_consent(Arc::new(
            specforge_effects::testing::MemoryConsent::approving_everything(),
        ));
    let mut served = Served::over(project(), server);

    let resp = call_tool(
        &mut served,
        "specforge.collect",
        json!({"run": true, "runner": "rust-test", "filter": "test(=adds)", "effects": "online"}),
    );

    let runs = machine.runs();
    assert_eq!(runs.len(), 1, "{resp}");
    let argv = &runs[0].argv;
    assert_eq!(argv[argv.len() - 2..], ["-E", "test(=adds)"], "{argv:?}");
}
