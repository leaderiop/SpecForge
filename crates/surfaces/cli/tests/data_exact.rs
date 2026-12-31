//! What a program acts on is data (D-26(1)): a path, a file's text, a diff, the `file` and `span` of a check, query
//! or export document, an MCP reply's structured result and a `--pick` of any of them are written exact, even under a
//! folder named like a key (`ASIAPACIFICSALES2024` is an AWS key id's shape) and with a key in a file's text, so a
//! program that edits from them writes the file back as it was and a diff applies. What a person reads (a check's human
//! report) still masks both.

use crate::support::mcp_process::{initialize, request};
use crate::support::{Cli, TestProject};
use specforge_test_macros::test as specforge_test;
use std::fs;

/// A folder named like an AWS key id: `ASIA` and 16 upper-case letters and digits.
const FOLDER: &str = "ASIAPACIFICSALES2024";
const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";

/// `spec/ASIAPACIFICSALES2024/a.spec`, unformatted, its contract quoting a key; `auth.spec` naming a type of
/// `types.spec` and one that does not exist (E003).
fn project() -> TestProject {
    let project = TestProject::new().raw_config(r#"{"name":"test","version":"0.1.0"}"#);
    let folder = project.root().join("spec").join(FOLDER);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("a.spec"), a_spec()).unwrap();
    fs::write(
        folder.join("auth.spec"),
        "behavior user_login \"Login\" {\n  types [auth_token, missing_token]\n}\n",
    )
    .unwrap();
    fs::write(
        folder.join("types.spec"),
        "type auth_token \"Token\" {\n}\n",
    )
    .unwrap();
    project
}

fn a_spec() -> String {
    format!("behavior bar \"Bar\" {{\ncontract   \"The system MUST use {KEY}\"\n}}\n")
}

/// `text` names the folder and holds no mask.
fn exact(what: &str, text: &str) {
    assert!(
        text.contains(&format!("spec/{FOLDER}/")) && !text.contains("‹masked›"),
        "{what}: {text}"
    );
}

#[specforge_test(requirement = "FEATURE-050")]
fn files_read_and_list_answer_the_file_exactly() {
    let project = project();
    let cli = Cli::on(&project);
    let read = cli
        .run(&["files", "read", &format!("spec/{FOLDER}/a.spec")])
        .exits(0)
        .answer();
    assert_eq!(read["path"], format!("spec/{FOLDER}/a.spec"));
    assert_eq!(read["text"], a_spec(), "{read}");
    assert_eq!(read["bytes"], a_spec().len());
    let list = cli.run(&["files", "list"]).exits(0);
    exact("files list", &list.stdout);
    assert!(
        list.stdout.contains(&format!("\"spec/{FOLDER}/a.spec\"")),
        "{}",
        list.stdout
    );
}

/// `format --diff` into a pipe is a patch: it names the file and quotes its text exactly, so it applies; `--check`
/// names the file exactly too.
#[specforge_test(requirement = "FEATURE-009")]
fn a_diff_and_a_check_into_a_pipe_name_the_file_and_its_text_exactly() {
    let project = project();
    let cli = Cli::on(&project);
    let diff = cli.run(&["format", "--diff"]);
    exact("format --diff", &diff.stdout);
    assert!(
        diff.stdout.contains(&format!(
            "--- spec/{FOLDER}/a.spec\n+++ spec/{FOLDER}/a.spec\n"
        )),
        "{}",
        diff.stdout
    );
    assert!(
        diff.stdout
            .contains(&format!("-contract   \"The system MUST use {KEY}\"\n")),
        "{}",
        diff.stdout
    );
    let check = cli.run(&["format", "--check"]).exits(1);
    assert_eq!(check.stdout, format!("spec/{FOLDER}/a.spec\n"));
}

/// A check's, a query's and an export's documents name the file exactly, and so does a picked `span`; a query's
/// field is the file's text. The human report a person reads masks the folder.
#[specforge_test(requirement = "FEATURE-050")]
fn documents_and_a_picked_span_name_the_file_exactly_and_the_report_masks_it() {
    let project = project();
    let cli = Cli::on(&project);
    let check = cli.run(&["check", "--format", "json"]);
    exact("check --format json", &check.stdout);
    let e003 = check
        .json()
        .as_array()
        .and_then(|all| all.iter().position(|d| d["code"] == "E003"))
        .unwrap_or_else(|| panic!("no E003: {}", check.stdout));
    let pick = format!(".[{e003}].span");
    let span = cli.run(&["check", "--format", "json", "--pick", &pick]);
    exact("--pick .[n].span", &span.stdout);
    let query = cli.run(&["query", "bar", "--format", "json"]).exits(0);
    exact("query --format json", &query.stdout);
    assert!(query.stdout.contains(KEY), "{}", query.stdout);
    let graph = cli.run(&["export", "--format", "graph"]).exits(0);
    exact("export --format graph", &graph.stdout);
    let markdown = cli.run(&["export", "--format", "markdown"]).exits(0);
    assert!(
        markdown
            .stdout
            .contains(&format!("`spec/{FOLDER}/a.spec:1`")),
        "{}",
        markdown.stdout
    );

    let human = cli.run(&["check"]);
    let shown = format!("{}{}", human.stdout, human.stderr);
    assert!(
        shown.contains("spec/‹masked›/auth.spec") && !shown.contains(FOLDER),
        "{shown}"
    );
}

/// An MCP reply's structured result names the file exactly.
#[specforge_test(requirement = "FEATURE-050")]
fn an_mcp_reply_names_the_file_exactly() {
    let project = project();
    let replies = Cli::on(&project).mcp_session(&[
        initialize(1),
        request(
            2,
            "tools/call",
            serde_json::json!({"name": "specforge.query", "arguments": {"entity_id": "auth_token"}}),
        ),
        request(
            3,
            "tools/call",
            serde_json::json!({"name": "specforge.validate", "arguments": {}}),
        ),
    ]);
    for id in [2, 3] {
        let reply = replies
            .iter()
            .find(|reply| reply["id"] == id)
            .unwrap_or_else(|| panic!("no reply {id}: {replies:?}"));
        exact(&format!("MCP reply {id}"), &reply.to_string());
    }
}
