//! A command an extension declares is an MCP tool that always answers JSON: the host lists it with no `format`
//! input, asks the command for json, and returns one object on stdout as structured content (ADR 0008, ADR 0011).
//! Its input carries the evidence of the project's recorded test report.

use crate::fake_extension::{EXT, FakeExtension};
use serde_json::json;
use specforge_mcp::testing::{Served, rpc};
use specforge_project::SharedRuntime;
use specforge_project::testing::TestProject;
use specforge_test::prelude::*;
use std::sync::Arc;

const REPORT: &str = "specforge.cmds.report";

/// The project `@test/cmds` is served over: it enables the fake, `main.spec` its one (empty) source.
fn cmds_project() -> TestProject {
    TestProject::new()
        .config(|c| c["name"] = json!("cmds"))
        .enabling(&[EXT])
        .file("main.spec", "")
}

/// A server over `project`, its extensions running in `ext`, initialized at MCP 2025-06-18 (the first revision
/// with structured content).
fn served(project: TestProject, ext: &Arc<FakeExtension>) -> Served {
    Served::initialized_in_with(
        project,
        ext.runtime() as SharedRuntime,
        json!({"protocolVersion": "2025-06-18"}),
    )
}

#[specforge_test(requirement = "FEATURE-104")]
#[specforge_test(requirement = "FEATURE-125")]
fn over_mcp_a_command_answers_json_as_structured_content() {
    let answer = json!({"covered": 3, "files": ["a.rs", "b.rs"]});
    let ext = Arc::new(FakeExtension::new().with_output(
        "cmd__report",
        json!({"exit_code": 0, "stdout": answer.to_string(), "stderr": ""}),
    ));
    let mut served = served(cmds_project(), &ext);

    // The auto-promoted tool has no format argument: the host always asks for json.
    let listed = rpc::call(&mut served, "tools/list", json!({}));
    let tool = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == REPORT)
        .unwrap_or_else(|| panic!("{REPORT} is listed: {listed}"));
    let properties = &tool["inputSchema"]["properties"];
    assert!(properties.get("style").is_some(), "{tool}");
    assert!(properties.get("format").is_none(), "{tool}");

    let response = served.call_tool(REPORT, json!({"style": "json"}));
    let result = &response["result"];
    assert_eq!(result["isError"], false, "{response}");
    assert_eq!(result["structuredContent"], answer, "{response}");
    assert_eq!(rpc::tool_json(&response), answer);

    // The export was reached once, asked for json.
    let calls = ext.calls();
    let [(extension, export, input)] = calls.as_slice() else {
        panic!("one call: {calls:?}")
    };
    assert_eq!((extension.as_str(), export.as_str()), (EXT, "cmd__report"));
    assert_eq!(input["format"], "json", "{input}");
    assert_eq!(input["args"]["style"], "json", "{input}");
}

#[specforge_test(requirement = "FEATURE-125")]
fn over_mcp_a_command_is_sent_the_recorded_evidence() {
    let evidence = |project: TestProject| {
        let ext = Arc::new(FakeExtension::new().with_output(
            "cmd__report",
            json!({"exit_code": 0, "stdout": "{}", "stderr": ""}),
        ));
        let reply = served(project, &ext).call_tool(REPORT, json!({"style": "md"}));
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        let calls = ext.calls();
        let [(_, _, input)] = calls.as_slice() else {
            panic!("one call: {calls:?}")
        };
        input.get("evidence").cloned()
    };

    // A recorded report is sent as recorded evidence.
    let recorded = cmds_project().file(
        "specforge-report.json",
        r#"{"runner":"fixture","results":{}}"#,
    );
    assert_eq!(
        evidence(recorded),
        Some(json!({"state": "recorded", "entities": {}}))
    );
    // No report: the input carries no evidence.
    assert_eq!(evidence(cmds_project()), None);
}
