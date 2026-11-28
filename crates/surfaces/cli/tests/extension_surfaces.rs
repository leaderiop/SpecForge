//! What the two surfaces serve from a project's extension commands: `@gsd/core`'s MCP tools as `tools/list` lists
//! them and, for each, the `specforge gsd` command line of the same name, answering alike; and, over the vendored
//! sandbox probe, the project root each surface tells a command and the shape a trapped command fails in. The command
//! input's evidence is pinned over MCP's in-process fake (`mcp/tests/command_answers.rs`). The help the host renders
//! from a declaration is pinned once, over a fake, in `src/extension_command.rs`.

use crate::support::mcp_process::{self, find_response, request as mcp_request};
use crate::support::{Cli, TestProject};
use serde_json::Value;
use specforge_mcp::testing::{Served, rpc};
use specforge_test_macros::test as specforge_test;

/// The MCP revision with structured content (2025-06-18).
const STRUCTURED: &str = "2025-06-18";

const GSD: &str = "@gsd/core";

/// One milestone, one phase with two success criteria (no gsd/W103) holding the one requirement (no gsd/E101).
const GSD_TEXT: &str = "requirement ALPHA-01 \"Alpha\" {\n  text \"Users need alpha\"\n  category \"c\"\n  tier v1\n}\n\n\
milestone v1.0 \"One\" {\n}\n\n\
phase 01 \"Alpha\" {\n  milestone v1.0\n  slug \"alpha\"\n  goal \"Alpha works\"\n  requirements [ALPHA-01]\n  \
success_criteria [\"Alpha starts\", \"Alpha stops\"]\n}\n";

/// A project enabling `@gsd/core` with its required peer, `main.spec` its one source.
fn gsd_project() -> TestProject {
    TestProject::new()
        .raw_config(
            r#"{"name":"p","version":"0.1.0","extensions":["@specforge/checks","@gsd/core"]}"#,
        )
        .file("main.spec", GSD_TEXT)
}

/// Every tool `specforge mcp` lists for the gsd project, in order.
fn listed_tools() -> Vec<Value> {
    let mut served = Served::rooted_at(gsd_project(), STRUCTURED);
    rpc::call(&mut served, "tools/list", serde_json::json!({}))["result"]["tools"]
        .as_array()
        .unwrap()
        .clone()
}

/// The gsd command a gsd tool runs, as the command line names it.
fn cli_name(tool: &Value) -> String {
    let name = tool["name"].as_str().unwrap();
    let id = name
        .strip_prefix("specforge.gsd.")
        .unwrap_or_else(|| panic!("{name} is not a gsd tool"));
    id.replace('_', "-")
}

/// `specforge gsd <args>`'s stdout, at a fixed width and without colour.
fn gsd_help(dir: &TestProject, args: &[&str]) -> String {
    let mut argv = vec!["gsd"];
    argv.extend(args);
    let output = Cli::on(dir)
        .env("COLUMNS", "100")
        .env("NO_COLOR", "1")
        .command(&argv)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn pinned_gsd_tools_listing() {
    let tools = listed_tools();
    // The listed order, core first: pinned apart from the schemas.
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    insta::assert_json_snapshot!("gsd_tool_names", names);
    let gsd: Vec<&Value> = tools.iter().filter(|t| t["source"] == GSD).collect();
    insta::assert_json_snapshot!("gsd_tools", gsd);
}

/// The commands `specforge gsd --help` lists, in order, without clap's own `help`.
fn listed_commands(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_string)
        .collect()
}

#[specforge_test(requirement = "FEATURE-125")]
fn every_gsd_tool_is_a_gsd_command_line() {
    let dir = gsd_project();
    let tools = listed_tools();
    let gsd: Vec<&Value> = tools
        .iter()
        .filter(|t| t["source"] == GSD && t["name"] != "specforge.gsd.help")
        .collect();
    assert!(!gsd.is_empty());
    let commands: Vec<String> = gsd.iter().map(|t| cli_name(t)).collect();
    // `specforge gsd <unknown>` would list them too, but as an error: `--help` lists them.
    assert_eq!(listed_commands(&gsd_help(&dir, &["--help"])), commands);
    for (tool, command) in gsd.iter().zip(&commands) {
        let help = gsd_help(&dir, &[command, "--help"]);
        let description = tool["description"].as_str().unwrap();
        assert!(help.starts_with(description), "{command}: {help}");
        assert!(
            help.contains(&format!("Usage: specforge gsd {command} ")),
            "{help}"
        );
        let schema = &tool["inputSchema"];
        let required: Vec<&str> = schema["required"]
            .as_array()
            .map(|r| r.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        for (name, property) in schema["properties"].as_object().unwrap() {
            let shown = if required.contains(&name.as_str()) {
                format!("<{}>", name.to_uppercase())
            } else {
                format!("--{}", name.replace('_', "-"))
            };
            assert!(help.contains(&shown), "{command}: no {shown} in {help}");
            // `dry_run` is the host's option on a writing command, worded by each surface; the rest are declared.
            if name == "dry_run" {
                continue;
            }
            if let Some(text) = property["description"].as_str() {
                assert!(
                    help.contains(text),
                    "{command}: {name}'s description: {help}"
                );
            }
        }
    }
}

/// `specforge gsd <args> --format json`'s stdout, as JSON.
fn gsd_json(dir: &TestProject, args: &[&str]) -> Value {
    let mut argv = vec!["gsd"];
    argv.extend(args);
    argv.extend(["--format", "json"]);
    let output = Cli::on(dir).command(&argv).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[specforge_test(requirement = "FEATURE-125")]
fn the_cli_and_mcp_answer_one_command_alike() {
    let dir = gsd_project();
    let calls = [
        (vec!["stats"], serde_json::json!({})),
        (vec!["progress-report"], serde_json::json!({})),
        (
            vec!["progress-report", "--phase", "v1.0/01"],
            serde_json::json!({"phase": "v1.0/01"}),
        ),
    ];
    let mut served = Served::rooted_at(dir, STRUCTURED);
    for (argv, arguments) in &calls {
        let name = format!("specforge.gsd.{}", argv[0].replace('-', "_"));
        let response = served.call_tool(&name, arguments.clone());
        assert_eq!(response["result"]["isError"], false, "{argv:?}: {response}");
        let cli = gsd_json(served.project(), argv);
        assert_eq!(response["result"]["structuredContent"], cli, "{argv:?}");
        // Each answer reports the project's one phase (a non-empty document).
        assert_eq!(cli["phases"][0]["number"], "01", "{argv:?}: {cli}");
        if argv[0] == "stats" {
            assert_eq!(cli["requirements_total"], 1, "{cli}");
        }
    }
}

#[specforge_test(requirement = "FEATURE-125")]
fn one_mistake_is_one_message_in_each_surfaces_shape() {
    let dir = gsd_project();
    let mistakes = [
        (vec!["plan-coverage"], serde_json::json!({})),
        (
            vec!["surface", "bogus"],
            serde_json::json!({"action": "bogus"}),
        ),
    ];
    let mut served = Served::rooted_at(dir, STRUCTURED);
    let mut ran = 0;
    for (argv, arguments) in &mistakes {
        let name = format!("specforge.gsd.{}", argv[0].replace('-', "_"));
        let response = served.call_tool(&name, arguments.clone());
        let mut args = vec!["gsd"];
        args.extend(argv.iter().copied());
        args.extend(["--format", "json"]);
        let output = Cli::on(served.project()).command(&args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{argv:?}: {output:?}");
        let cli: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(cli["code"], "INVALID_INPUT", "{argv:?}: {cli}");
        let mcp: Value =
            serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(mcp["code"], "invalid_input", "{argv:?}: {response}");
        if cli["message"]
            .as_str()
            .unwrap()
            .starts_with("missing required arg")
        {
            // A missing argument is every MCP tool's sentence, not the arg rule's (ADR 0275 D2).
            assert_eq!(
                mcp["message"], "Missing required parameter: phase",
                "{argv:?}"
            );
            assert_eq!(cli["message"], "missing required arg 'phase'", "{argv:?}");
        } else {
            assert_eq!(
                cli["message"],
                "action must be one of list, status, enable, disable, reset, profile, got 'bogus'",
                "{argv:?}"
            );
            assert_eq!(mcp["message"], cli["message"], "{argv:?}");
        }
        ran += 1;
    }
    assert_eq!(ran, 2);
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_command_without_gates_runs_as_today() {
    let dir = gsd_project();
    let output = Cli::on(&dir)
        .command(&["gsd", "stats", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    insta::assert_json_snapshot!(
        "a_command_without_gates_runs_as_today",
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    );
}

/// A project enabling the vendored sandbox probe (`fixtures/sandbox-probe`),
/// whose `probe` command prints its whole input and whose `trap` command
/// traps.
fn probe_project() -> TestProject {
    TestProject::new()
        .raw_config(r#"{"name":"p","version":"0.1.0","extensions":["./probe.wasm"]}"#)
        .file(
            "probe.wasm",
            std::fs::read(specforge_component::committed::PROBE.path()).unwrap(),
        )
        .file("t.spec", "probe_target t1 \"Target\" {\n}\n")
}

/// `specforge mcp .` run in `dir` (the project served by a relative path), fed an `initialize` and `requests`, and
/// every line it wrote, parsed: the one process session of these tests, since the binary resolves the `[ROOT]`
/// argument from the working directory.
fn mcp_served_at_dot(dir: &TestProject, requests: &[String]) -> Vec<Value> {
    let mut all = vec![mcp_request(
        0,
        "initialize",
        serde_json::json!({
            "protocolVersion": STRUCTURED,
            "capabilities": {},
            "clientInfo": {"name": "e2e", "version": "0"}
        }),
    )];
    all.extend_from_slice(requests);
    mcp_process::session(dir, dir.root(), ".", &all, &[])
}

fn tool_call(id: u64, name: &str, arguments: Value) -> String {
    mcp_request(
        id,
        "tools/call",
        serde_json::json!({"name": name, "arguments": arguments}),
    )
}

#[specforge_test(requirement = "FEATURE-125")]
fn a_command_is_told_the_project_root_on_each_surface() {
    let dir = probe_project();
    let output = Cli::on(&dir)
        .bare_command(&["probe", "probe", "--path", ".", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    let cli: Value = serde_json::from_slice(&output.stdout).unwrap();
    let canonical = std::fs::canonicalize(dir.root()).unwrap();
    assert_eq!(cli["cwd"], canonical.display().to_string());

    let responses = mcp_served_at_dot(
        &dir,
        &[tool_call(1, "specforge.probe.probe", serde_json::json!({}))],
    );
    let response = find_response(&responses, 1).unwrap();
    // The probe exits 3: its output rides in the refusal's data (ADR 0252).
    let error: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let mcp: Value = serde_json::from_str(error["data"]["stdout"].as_str().unwrap()).unwrap();
    assert_eq!(mcp["cwd"], cli["cwd"], "{response}");
}

#[specforge_test(requirement = "FEATURE-125")]
fn a_trapped_command_fails_in_each_surfaces_shape() {
    let dir = probe_project();
    let prefix = "command cmd__trap() of '@test/probe' trapped: ";
    let output = Cli::on(&dir)
        .command(&["probe", "trap", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.trim_end().lines().count(), 1, "{stderr}");
    let cli: Value = serde_json::from_str(stderr.trim_end()).unwrap();
    assert_eq!(cli["code"], "E028", "{cli}");
    assert!(
        cli["message"].as_str().unwrap().starts_with(prefix),
        "{cli}"
    );
    assert!(cli["suggestion"].is_string(), "{cli}");

    let response =
        Served::rooted_at(dir, STRUCTURED).call_tool("specforge.probe.trap", serde_json::json!({}));
    assert_eq!(response["result"]["isError"], true, "{response}");
    let mcp: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(mcp["code"], "internal_error", "{mcp}");
    assert_eq!(mcp["diagnostic"]["code"], "E028", "{mcp}");
    assert!(
        mcp["message"].as_str().unwrap().starts_with(prefix),
        "{mcp}"
    );
}

#[specforge_test(requirement = "FEATURE-131")]
fn a_read_only_commands_help_and_output_are_unchanged() {
    let dir = gsd_project();
    // A writing command offers a dry run: the help can show one.
    let pause = gsd_help(&dir, &["pause", "--help"]);
    assert!(pause.contains("--dry-run"), "{pause}");
    for command in ["stats", "health", "progress-report"] {
        let help = gsd_help(&dir, &[command, "--help"]);
        assert!(!help.contains("dry-run"), "{command}: {help}");
    }
}

#[specforge_test(requirement = "FEATURE-013")]
fn hand_written_host_files_are_never_read_or_written() {
    let hand = [
        (
            ".claude/skills/x/SKILL.md",
            "---\nname: x\n---\nhand written\n",
        ),
        (".claude/settings.json", "{\"hooks\": {}}\n"),
        (
            ".mcp.json",
            "{\"mcpServers\": {\"mine\": {\"command\": \"mine\"}}}\n",
        ),
        (
            ".codex/config.toml",
            "[mcp_servers.mine]\ncommand = \"mine\"\n",
        ),
    ];
    let dir = gsd_project();
    for (path, text) in hand {
        dir.write(path, text);
    }
    for args in [
        &["check"][..],
        &["doctor"][..],
        &["gsd", "stats", "--format", "json"][..],
        &["settings"][..],
        &["format", "--check"][..],
    ] {
        let _ = Cli::on(&dir).command(args).output().unwrap();
    }
    for (path, text) in hand {
        let kept = std::fs::read_to_string(dir.root().join(path)).unwrap();
        assert_eq!(kept, text, "{path} is hand-written: no command touches it");
    }
    assert!(
        !dir.root().join(".claude/agents").exists() && !dir.root().join(".cursor").exists(),
        "no command created a host directory"
    );
}
