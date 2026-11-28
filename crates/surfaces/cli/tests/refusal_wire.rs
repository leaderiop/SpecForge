//! What the CLI prints for the refusals of analyze and trace, pinned once before any of them moves.
//! ADR 0029 D9a: the human rendering and the streams are the binary contract, so each run is printed
//! whole (`$ specforge …`, the exit code, both streams), the project root redacted.

use crate::support::{Cli, TestProject, mcp_process};
use std::path::Path;

const REQUIREMENTS: &str = concat!(
    "requirement login \"Log in\" {\n  text \"Users MUST log in\"\n  category \"auth\"\n  tier v1\n}\n\n",
    "requirement logout \"Log out\" {\n  text \"Users MUST log out\"\n  category \"auth\"\n  tier v1\n}\n\n",
    "milestone v1.0 \"One\" {\n}\n\n",
    "phase 01 \"Sessions\" {\n  milestone v1.0\n  slug \"sessions\"\n  goal \"Sessions work\"\n",
    "  requirements [login, logout]\n  success_criteria [\"Log in works\", \"Log out works\"]\n}\n",
);

fn project(extensions: &[&str]) -> TestProject {
    TestProject::new()
        .enabling(extensions)
        .file("main.spec", REQUIREMENTS)
}

/// `text` with `root` (as spelled and canonical) redacted.
fn redacted(mut text: String, root: &Path) -> String {
    let mut spellings = vec![root.display().to_string()];
    if let Ok(canonical) = std::fs::canonicalize(root) {
        spellings.push(canonical.display().to_string());
    }
    spellings.sort_by_key(|path| std::cmp::Reverse(path.len()));
    for path in spellings {
        text = text.replace(&path, "<root>");
    }
    text
}

/// `$ specforge args`, `[exit N]`, then both streams.
fn transcript(args: &[&str], run: &crate::support::Run) -> String {
    format!(
        "$ specforge {}\n[exit {}]\n[stdout]\n{}[stderr]\n{}\n",
        args.join(" "),
        run.code,
        run.stdout,
        run.stderr
    )
}

/// `$ specforge args`, `[exit N]`, then both streams, with the root redacted.
fn printed(project: &TestProject, args: &[&str]) -> String {
    let run = Cli::on(project).run(args);
    redacted(transcript(args, &run), project.root())
}

#[test]
fn analyze_and_trace_refusals_print_as_pinned() {
    let both = ["@specforge/checks", "@gsd/core"];
    let p = project(&both).file("bad.json", "{not json");
    let r = project(&both).file("specforge-report.json", "{not json");

    let mut out = String::new();
    for args in [
        &["analyze", "contrakts"][..],
        &["analyze", "contrakts", "--format", "json"],
        &["analyze", "zzzzzz", "--format", "json"],
        &["analyze", "--test-results", "none.json"],
        &["analyze", "--test-results", "none.json", "--format", "json"],
        &["analyze", "--test-results", "bad.json", "--format", "json"],
    ] {
        out.push_str(&printed(&p, args));
    }
    for args in [&["analyze"][..], &["analyze", "--format", "json"]] {
        out.push_str(&printed(&r, args));
    }
    insta::assert_snapshot!("analyze_refusals", out);

    let mut out = String::new();
    for args in [
        &["trace", "logn"][..],
        &["trace", "logn", "--format", "human"],
        &["trace", "zzzzzzzz"],
        &["trace", "zzzzzzzz", "--format", "human"],
    ] {
        out.push_str(&printed(&p, args));
    }
    insta::assert_snapshot!("trace_refusals", out);
}

const HELLO: &str = concat!(
    "requirement authenticate_user \"Authenticate a user with credentials\" {\n",
    "  text     \"Given valid credentials, returns an auth token\"\n  category \"auth\"\n  tier     v1\n}\n\n",
    "requirement user_logged_in \"User successfully logged in\" {\n",
    "  text     \"A login is recorded once\"\n  category \"auth\"\n  tier     v1\n}\n\n",
    "milestone v1.0 \"One\" {\n}\n",
);
const AUDIT: &str = concat!(
    "phase 01 \"Audit a login\" {\n  milestone        v1.0\n  slug             \"audit-login\"\n",
    "  goal             \"Records each login\"\n  requirements     [authenticate_user, user_logged_in]\n",
    "  success_criteria [\"The login is recorded\", \"The record is kept\"]\n}\n",
);

/// A gsd project with `@code/core`, `spec/hello.spec` holding the requirements and `spec/a.spec` the phase naming
/// them, which a rename of `user_logged_in` edits first.
fn changeable() -> TestProject {
    let project = TestProject::new()
        .enabling(&["@specforge/checks", "@gsd/core", "@code/core"])
        .config(|config| config["spec_root"] = "spec".into())
        .file("spec/hello.spec", HELLO)
        .file("spec/a.spec", AUDIT);
    Cli::on(&project).run(&["check"]);
    project
}

#[cfg(unix)]
fn chmod(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Whether a 0444 file still opens for writing (this user is root): nothing to pin then.
#[cfg(unix)]
fn permissions_do_not_bind(dir: &Path) -> bool {
    let probe = dir.join("probe");
    std::fs::write(&probe, b"").unwrap();
    chmod(&probe, 0o444);
    let writable = std::fs::OpenOptions::new().write(true).open(&probe).is_ok();
    chmod(&probe, 0o644);
    writable
}

/// `$ specforge args` from `dir` with no `--path` (init), `dir` redacted.
#[cfg(unix)]
fn printed_in(dir: &Path, args: &[&str]) -> String {
    let bare = TestProject::new();
    let run = Cli::on(&bare).in_dir(dir).bare(args);
    redacted(transcript(args, &run), dir)
}

/// The MCP tool calls, each reply's error printed as the server answered it, the root redacted.
#[cfg(unix)]
fn printed_mcp(project: &TestProject, calls: &[(&str, serde_json::Value)]) -> String {
    let mut requests = vec![mcp_process::initialize(0)];
    for (id, (name, arguments)) in calls.iter().enumerate() {
        requests.push(mcp_process::request(
            id as u64 + 1,
            "tools/call",
            serde_json::json!({"name": name, "arguments": arguments}),
        ));
    }
    let responses = Cli::on(project).mcp_session(&requests);
    let mut text = String::new();
    for (id, (name, _)) in calls.iter().enumerate() {
        let response = mcp_process::find_response(&responses, id as u64 + 1)
            .unwrap_or_else(|| panic!("no reply to {name}: {responses:?}"));
        text.push_str(&format!(
            "$ mcp {name}\n{}\n",
            mcp_process::tool_error(response)
        ));
    }
    redacted(text, project.root())
}

#[cfg(unix)]
#[specforge_test_macros::test(requirement = "FEATURE-006")]
fn project_change_refusals_print_as_pinned() {
    use std::fs;
    let scratch = tempfile::TempDir::new().unwrap();
    if permissions_do_not_bind(scratch.path()) {
        return;
    }
    let mut out = String::new();

    // A typed edit cannot write a file.
    let p = changeable();
    let hello = p.root().join("spec/hello.spec");
    chmod(&hello, 0o444);
    out.push_str(&printed(&p, &["set", "authenticate_user", "tier", "v2"]));
    out.push_str(&printed(
        &p,
        &["set", "authenticate_user", "tier", "v2", "--format", "json"],
    ));
    chmod(&hello, 0o644);

    // A typed edit cannot create a file.
    let p = changeable();
    let spec = p.root().join("spec");
    chmod(&spec, 0o555);
    out.push_str(&printed(
        &p,
        &["new", "milestone", "v2.0", "Two", "--in", "spec/fresh.spec"],
    ));
    chmod(&spec, 0o755);

    // The lock plan cannot write specforge.json.
    let p = changeable();
    let config = p.root().join("specforge.json");
    chmod(&config, 0o444);
    out.push_str(&printed(&p, &["add", "@rust/cargo"]));
    out.push_str(&printed(&p, &["add", "@rust/cargo", "--format", "json"]));
    chmod(&config, 0o644);

    // init cannot write .gitignore, cannot write its config, cannot read .gitignore.
    let demo = scratch.path().join("demo");
    fs::create_dir(&demo).unwrap();
    fs::write(demo.join(".gitignore"), "target/\n").unwrap();
    chmod(&demo.join(".gitignore"), 0o444);
    out.push_str(&printed_in(&demo, &["init"]));
    out.push_str(&printed_in(&demo, &["init", "--format", "json"]));
    chmod(&demo.join(".gitignore"), 0o644);
    let demo2 = scratch.path().join("demo2");
    fs::create_dir(&demo2).unwrap();
    chmod(&demo2, 0o555);
    out.push_str(&printed_in(&demo2, &["init"]));
    chmod(&demo2, 0o755);
    let demo3 = scratch.path().join("demo3");
    fs::create_dir(&demo3).unwrap();
    fs::write(demo3.join(".gitignore"), "target/\n").unwrap();
    chmod(&demo3.join(".gitignore"), 0o000);
    out.push_str(&printed_in(&demo3, &["init"]));
    chmod(&demo3.join(".gitignore"), 0o644);

    // format writes each file alone: its own failure, the code ADR 0021 D7 documents.
    let p = changeable();
    let hello = p.root().join("spec/hello.spec");
    fs::write(&hello, format!("{HELLO}\n\n\n")).unwrap();
    chmod(&hello, 0o444);
    out.push_str(&printed(&p, &["format"]));
    chmod(&hello, 0o644);

    // Over MCP the code is the kind; the message is what differs.
    let p = changeable();
    let hello = p.root().join("spec/hello.spec");
    chmod(&hello, 0o444);
    out.push_str(&printed_mcp(
        &p,
        &[
            (
                "specforge.rename",
                serde_json::json!({"entity_id": "user_logged_in", "new_name": "login_done"}),
            ),
            (
                "specforge.edit",
                serde_json::json!({"edits": [
                    {"op": "set", "entity_id": "01", "field": "goal", "value": "Records every login"},
                    {"op": "set", "entity_id": "authenticate_user", "field": "tier", "value": "v2"},
                ]}),
            ),
        ],
    ));
    chmod(&hello, 0o644);

    insta::assert_snapshot!("project_change_refusals", out);
}

#[cfg(unix)]
#[specforge_test_macros::test(requirement = "FEATURE-138")]
fn an_unreadable_lock_refusals_print_as_pinned() {
    let p = TestProject::new()
        .enabling(&["@sdk/greet"])
        .file("specforge.lock", "not json");
    let mut out = String::new();
    for args in [
        &["update"][..],
        &["update", "--format", "json"],
        &["add", "./ext.wasm"],
        &["add", "./ext.wasm", "--format", "json"],
        &["remove", "@sdk/greet"],
        &["remove", "@sdk/greet", "--format", "json"],
        &["remove", "@acme/absent"],
        &["check"],
    ] {
        out.push_str(&printed(&p, args));
    }
    out.push_str(&printed_mcp(
        &p,
        &[
            (
                "specforge.add_extension",
                serde_json::json!({"specifiers": ["./ext.wasm"]}),
            ),
            (
                "specforge.remove_extension",
                serde_json::json!({"name": "@sdk/greet"}),
            ),
            (
                "specforge.remove_extension",
                serde_json::json!({"name": "@acme/absent"}),
            ),
        ],
    ));
    insta::assert_snapshot!("unreadable_lock_refusals", out);
}
