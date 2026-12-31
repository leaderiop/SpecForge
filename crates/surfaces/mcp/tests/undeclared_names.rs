//! What an unknown name is answered where no project can say what its extensions declare (D-36(10)).

use crate::support::*;
use serde_json::json;
use specforge_mcp::McpServer;
use specforge_test::prelude::*;

const CHECKS: &str = "@specforge/checks";

/// The refusal of an unknown name says what keeps the project from knowing it (D-36(10)), on each request kind.
#[specforge_test(requirement = "INVARIANT-066")]
fn an_unknown_name_in_a_broken_project_names_the_cause() {
    let calls = [
        ("tools/call", json!({"name": "specforge.gsd.stats"})),
        ("prompts/get", json!({"name": "specforge.gsd.plan"})),
        ("resources/read", json!({"uri": "specforge://gsd/none"})),
    ];
    let mut server = TestProject::new().enabling(&[CHECKS]).serve_components();
    for (method, params) in &calls {
        let said = call(&mut server, method, params.clone())["error"]["message"].to_string();
        assert!(
            said.contains("Unknown") && !said.contains("cannot say"),
            "{method}: {said}"
        );
    }
    let mut none = McpServer::new();
    call(&mut none, "initialize", json!({}));
    for (method, params) in &calls {
        let said = call(&mut none, method, params.clone())["error"]["message"].to_string();
        assert!(said.contains("no project is served"), "{method}: {said}");
    }
    server.write(
        "specforge.json",
        &json!({"name": "p", "version": "0.1.0", "extensions": ["@gone/ext"]}).to_string(),
    );
    for (method, params) in &calls {
        let said = call(&mut server, method, params.clone())["error"]["message"].to_string();
        assert!(
            said.contains("Unknown") && said.contains("the extension '@gone/ext' did not load"),
            "{method}: {said}"
        );
    }
    let asked = json!({"name": "gsd.plan"});
    let said = call_tool(&mut server, "specforge.prompt", asked).to_string();
    assert!(
        said.contains("no prompt 'gsd.plan' (the project cannot say"),
        "{said}"
    );
}
