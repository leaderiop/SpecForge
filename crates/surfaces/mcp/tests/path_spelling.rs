//! A reply names each file an operation opened or wrote from the project root, however the call spelled it
//! (ADR 0102).

use crate::support::*;
use serde_json::{Value, json};
use specforge_test_macros::test as specforge_test;

const UNFORMATTED: &str = "behavior messy \"Messy\" {\ncontract \"The system MUST work\"\n}\n";

/// The unformatted `a.spec` and `b.spec`, served.
fn server_with_unformatted() -> Served {
    TestProject::new()
        .file("a.spec", UNFORMATTED)
        .file("b.spec", UNFORMATTED.replace("messy", "other"))
        .serve(&[TestExtension::software()])
}

#[specforge_test(requirement = "FEATURE-068")]
fn format_reply_names_files_from_the_project_root() {
    let mut server = server_with_unformatted();
    let absolute = server.root().join("a.spec");

    let everything = tool(&mut server, "specforge.format", json!({"diff": true}));
    assert_eq!(
        everything["changed_files"],
        json!(["a.spec", "b.spec"]),
        "{everything}"
    );
    assert_eq!(
        everything["diffs"][0]["file_path"], "a.spec",
        "{everything}"
    );

    for arguments in [
        json!({"paths": ["a.spec"]}),
        json!({"paths": [absolute.to_str().unwrap()]}),
    ] {
        let reply = tool(&mut server, "specforge.format", arguments.clone());
        assert_eq!(reply["changed_files"], json!(["a.spec"]), "{arguments}");
        assert_eq!(reply["changed_files"], reply["files_written"], "{reply}");
        // The file is now canonical: put it back for the next call.
        std::fs::write(&absolute, UNFORMATTED).unwrap();
    }
}

#[specforge_test(requirement = "FEATURE-070")]
fn render_output_files_are_named_from_the_project_root() {
    let mut server = TestProject::new()
        .file("test.spec", "behavior alpha \"Alpha\" {\n}\n")
        .serve(&[TestExtension::software()]);

    let reply: Value = tool(
        &mut server,
        "specforge.render",
        json!({"format": "json", "out_dir": "out"}),
    );

    assert_eq!(reply["output_files"], json!(["out/graph.json"]), "{reply}");
}

/// The report a collect wrote is named from the project root. `@rust/test` answers facts only, so its collect
/// writes the report when the report still holds that runner's tests: the facts-only answer clears them.
#[specforge_test(requirement = "FEATURE-070")]
fn collect_reply_names_the_report_from_the_project_root() {
    let mut server = TestProject::new()
        .enabling(&["@code/core", "@rust/cargo", "@rust/source", "@rust/test"])
        .file("Cargo.toml", "")
        .file(
            ".specforge/reports/rust-test.xml",
            r#"<testsuites><testsuite name="demo" tests="1"><testcase name="tests::works" classname="demo"/></testsuite></testsuites>"#,
        )
        .file(
            "specforge-report.json",
            json!({"results": {"alpha": {"tests": [{"name": "works", "status": "passed", "runner": "rust-test"}]}}})
                .to_string(),
        )
        .serve_components();

    let reply = tool(&mut server, "specforge.collect", json!({}));

    assert_eq!(reply["report"], "specforge-report.json", "{reply}");
    let written = std::fs::read_to_string(server.root().join("specforge-report.json")).unwrap();
    let written: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(
        written["results"],
        json!({}),
        "rust-test's old tests are cleared: {written}"
    );
}

const LIMIT: &str = "invariant session_limit \"Limit\" {\n  guarantee \"x\"\n}\n";
const LOGOUT: &str = "behavior logout \"Logout\" {\n  invariants [sesion_limit]\n}\n";

/// Files named by a request are read into their source key (ADR 0195). `@test/ext` declares the kinds: `behavior`
/// not testable (no verify-stub fix), and `type`, which the edits create.
fn named_files() -> Served {
    TestProject::new()
        .config(|c| c["spec_root"] = json!("spec"))
        .file("spec/limit.spec", LIMIT)
        .file("spec/login.spec", LOGOUT)
        .serve(&[TestExtension::software()
            .kind("behavior", false)
            .kind("type", false)])
}

#[specforge_test_macros::test(requirement = "FEATURE-068")]
fn edit_reads_two_spellings_of_one_new_file_as_one_file() {
    let mut server = named_files();
    let create = |id: &str, file: &str| json!({"op": "create", "kind": "type", "id": id, "title": id, "file": file});
    let reply = tool(
        &mut server,
        "specforge.edit",
        json!({"edits": [create("alpha", "./spec/n.spec"), create("beta", "spec/n.spec")]}),
    );
    assert_eq!(reply["affected_files"], json!(["spec/n.spec"]), "{reply}");
    let written = std::fs::read_to_string(server.root().join("spec/n.spec")).unwrap();
    assert!(
        written.contains("type alpha") && written.contains("type beta"),
        "{written}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-068")]
fn edit_refuses_a_new_file_named_from_the_spec_root() {
    let mut server = named_files();
    let reply = call_tool(
        &mut server,
        "specforge.edit",
        json!({"edits": [{"op": "create", "kind": "type", "id": "alpha", "title": "alpha", "file": "n.spec"}]}),
    );
    let error = crate::tool_errors::mcp_error(&reply);
    assert_eq!(error["file"], "n.spec", "{error}");
    assert!(error["data"].get("suggestion").is_none(), "{error}");
    assert!(!server.root().join("n.spec").exists());
}

#[specforge_test(requirement = "FEATURE-069")]
fn outline_reads_an_absolute_spelling_of_a_source() {
    let mut server = named_files();
    let absolute = server.root().join("spec/login.spec");
    let by_key = tool(
        &mut server,
        "specforge.outline",
        json!({"file": "spec/login.spec"}),
    );
    let by_path = tool(
        &mut server,
        "specforge.outline",
        json!({"file": absolute.to_str().unwrap()}),
    );
    assert_eq!(by_path, by_key);
}

#[specforge_test_macros::test(requirement = "FEATURE-069")]
fn suggest_fixes_reads_a_spelling_of_its_file() {
    let mut server = named_files();
    let absolute = server.root().join("spec/login.spec");
    let fixes = |server: &mut Served, file: &str| {
        tool(
            server,
            "specforge.suggest_fixes",
            json!({"file_path": file}),
        )
    };
    let by_key = fixes(&mut server, "spec/login.spec");
    assert_eq!(by_key["fixes"].as_array().unwrap().len(), 2, "{by_key}");
    assert_eq!(fixes(&mut server, "./spec/login.spec"), by_key);
    assert_eq!(fixes(&mut server, absolute.to_str().unwrap()), by_key);
}

#[specforge_test(requirement = "FEATURE-069")]
fn outline_refuses_a_spec_root_spelling_as_the_view_does() {
    let mut server = named_files();
    let refused = |server: &mut Served, tool: &str, argument: &str| {
        let mut arguments = json!({});
        arguments[argument] = json!("login.spec");
        crate::tool_errors::mcp_error(&call_tool(server, tool, arguments))
    };
    let outline = refused(&mut server, "specforge.outline", "file");
    let fixes = refused(&mut server, "specforge.suggest_fixes", "file_path");
    assert_eq!(outline["code"], "file_not_found", "{outline}");
    assert_eq!(outline["argument"], "file", "{outline}");
    assert_eq!(outline["file"], "login.spec", "{outline}");
    assert!(outline["data"].get("suggestion").is_none(), "{outline}");
    // One refusal, one wording: the view's.
    assert_eq!(outline["message"], fixes["message"], "{outline} / {fixes}");
}

#[specforge_test_macros::test(requirement = "FEATURE-069")]
fn suggest_fixes_names_the_file_it_refuses() {
    let mut server = named_files();
    for file in ["nope.spec", "login.spec", "../x.spec"] {
        let reply = call_tool(
            &mut server,
            "specforge.suggest_fixes",
            json!({"file_path": file}),
        );
        let error = crate::tool_errors::mcp_error(&reply);
        assert_eq!(error["argument"], "file_path", "{file}: {error}");
        assert_eq!(error["file"], file, "{file}: {error}");
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-069")]
fn a_named_file_with_nothing_served_is_no_projects_file() {
    let mut server = unserved();
    for (tool, argument) in [
        ("specforge.outline", "file"),
        ("specforge.suggest_fixes", "file_path"),
    ] {
        let mut arguments = json!({});
        arguments[argument] = json!("spec/a.spec");
        let error = crate::tool_errors::mcp_error(&call_tool(&mut server, tool, arguments));
        assert_eq!(error["code"], "precondition_failed", "{tool}: {error}");
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .starts_with("no project is served, so 'spec/a.spec' is no project's file"),
            "{tool}: {error}"
        );
        assert_eq!(error["file"], "spec/a.spec", "{tool}: {error}");
    }
}

#[specforge_test(requirement = "FEATURE-068")]
fn format_refuses_a_path_that_names_nothing_about_paths() {
    let mut server = named_files();
    let reply = call_tool(
        &mut server,
        "specforge.format",
        json!({"paths": ["login.spec"], "check": true}),
    );
    let error = crate::tool_errors::mcp_error(&reply);
    assert_eq!(error["code"], "file_not_found", "{error}");
    assert_eq!(error["argument"], "paths", "{error}");
    assert_eq!(error["file"], "login.spec", "{error}");
    assert!(error["data"].get("suggestion").is_none(), "{error}");
    assert!(error["data"].get("failures").is_none(), "{error}");
}

#[specforge_test(requirement = "INVARIANT-020")]
fn a_reply_names_each_file_once() {
    let mut server = named_files();
    let reply = tool(
        &mut server,
        "specforge.rename",
        json!({"entity_id": "logout", "new_name": "signout"}),
    );
    assert_eq!(
        reply["affected_files"],
        json!(["spec/login.spec"]),
        "{reply}"
    );
    assert_eq!(reply["files_written"], reply["affected_files"], "{reply}");
    for edit in reply["edits"].as_array().unwrap() {
        assert_eq!(edit["file_path"], "spec/login.spec", "{reply}");
        assert_eq!(edit["range"]["file"], "spec/login.spec", "{reply}");
    }
    let outline = tool(
        &mut server,
        "specforge.outline",
        json!({"file": "spec/login.spec"}),
    );
    assert!(outline.is_object(), "{outline}");
    let error = crate::tool_errors::mcp_error(&call_tool(
        &mut server,
        "specforge.outline",
        json!({"file": "login.spec"}),
    ));
    assert_eq!(error["code"], "file_not_found", "{error}");
    assert!(error["data"].get("suggestion").is_none(), "{error}");
}
