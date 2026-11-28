//! One run prints the same bytes on both surfaces (ADR 0102): the documents are compared with no redaction of the
//! root, the CLI reaching its project through a symlink from a third directory and MCP serving its project
//! canonically.

use crate::support::TestProject;
use serde_json::{Value, json};
use specforge_mcp::testing::{rooted_server, rpc};
use specforge_test_macros::test as specforge_test;
use std::fs;

/// A project collected by `@rust/test` with its real peers, the JUnit report its last run left, one requirement and
/// one unformatted file.
fn project() -> TestProject {
    TestProject::new()
        .raw_config(
            r#"{"name":"col","spec_root":"spec","extensions":["@specforge/checks","@gsd/core","@code/core","@rust/cargo","@rust/source","@rust/test"]}"#,
        )
        .file(
            "spec/a.spec",
            "requirement alpha \"Alpha\" {\n  text \"Users can log in\"\n  category \"c\"\n  tier v2\n}\n",
        )
        .file(
            "spec/messy.spec",
            "requirement messy \"Messy\" {\ntext \"It works\"\ncategory \"c\"\n  tier v2\n}\n",
        )
        .file("Cargo.toml", "")
        .file(
            ".specforge/reports/rust-test.xml",
            r#"<testsuites><testsuite name="demo" tests="1"><testcase name="tests::works" classname="demo"/></testsuite></testsuites>"#,
        )
}

/// What `tool` answered on a server over `project`'s canonical root.
fn mcp_document(project: &TestProject, tool: &str, arguments: Value) -> Value {
    let mut server = rooted_server(&fs::canonicalize(project.root()).unwrap());
    rpc::call(&mut server, "initialize", json!({}));
    let resp = rpc::call_tool(&mut server, tool, arguments);
    let text = resp["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{resp}"));
    serde_json::from_str(text).unwrap()
}

#[cfg(unix)]
#[specforge_test(requirement = "INVARIANT-020")]
fn one_run_prints_the_same_bytes_on_both_surfaces() {
    let (cli_project, mcp_project) = (project(), project());
    let elsewhere = tempfile::TempDir::new().unwrap();
    let link = elsewhere.path().join("link");
    std::os::unix::fs::symlink(cli_project.root(), &link).unwrap();
    let cli = |args: &[&str]| {
        let mut args = args.to_vec();
        args.extend(["--path", link.to_str().unwrap(), "--format", "json"]);
        crate::support::Cli::on(&cli_project)
            .in_dir(elsewhere.path())
            .bare(&args)
            .json()
    };

    let cli_format = cli(&["format", "--check"]);
    let mcp_format = mcp_document(&mcp_project, "specforge.format", json!({"check": true}));
    assert_eq!(cli_format, mcp_format);

    let cli_collect = cli(&["collect", "--no-run"]);
    let mcp_collect = mcp_document(&mcp_project, "specforge.collect", json!({}));
    // The chain loaded whole (rust-source is `@rust/test`'s peer) and rust-test read the report on disk.
    let runners: Vec<(&Value, &Value)> = cli_collect["runners"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (&r["name"], &r["files"]))
        .collect();
    assert_eq!(
        runners,
        [
            (&json!("rust-cargo"), &json!(0)),
            (&json!("rust-source"), &json!(0)),
            (&json!("rust-test"), &json!(1))
        ],
        "{cli_collect}"
    );
    assert_eq!(cli_collect, mcp_collect);
}
