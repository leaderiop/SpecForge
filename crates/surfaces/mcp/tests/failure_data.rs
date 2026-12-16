//! What a failure says is typed where it is made (D-29(3)): a custom rule's failure names its entity as data and its
//! error as prose, and a failed migration's document keeps its marks in `McpError.data` (its paths exact, its results,
//! hook failures and diffs masked). A model reads no key either quotes, and every id and path exact.

use crate::support::*;
use serde_json::json;
use specforge_extension_sdk::prelude::*;
use specforge_wasm::testing::InProcessRuntime;
use std::sync::Arc;

/// A GitHub token a guest's error quotes, and one a `.spec` file's title holds.
const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
const TITLE: &str = "ghp_TITLEu8jzPde0IgxLd6GncfBAepfJBd0Kh8o";
/// An entity id shaped like a token: data, exact to a model.
const ID: &str = "ghp_IDENT4vUCsMehGAkWvj7FAc9QeWJKY40uvSw";
/// A folder named like an AWS key id.
const FOLDER: &str = "ASIAPACIFICSALES2024";
const RULES: &str = "@pin/rules";

/// `@pin/rules`: the kind `node` and the custom rule X007, decided by `validate__x007` ([`x007`]).
fn rules() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(RULES, "0.1.0"));
    c.kind("node", |k| {
        k.description("A node");
    });
    specforge_project::testing::declare_rules(
        &mut c,
        json!([{
            "code": "X007", "severity": "warning", "check": "custom",
            "message_template": "X007 '{id}' failed the custom check",
            "target_kind": "node", "wasm_function": "validate__x007"
        }]),
    );
    c
}

/// `validate__x007` cannot answer for any entity: the call errs with text that quotes a key (the way a guest's
/// error may quote the value it failed on).
fn x007(export: &str, _input: &[u8]) -> Option<Result<Vec<u8>, String>> {
    (export == "validate__x007").then(|| Err(format!("cannot read {KEY}")))
}

/// W148 names the entity the rule failed on exact and masks the error the guest wrote: in the validate reply's
/// diagnostics, whose `data` was exact whole before.
#[specforge_test_macros::test(requirement = "FEATURE-050")]
fn a_custom_rule_s_failure_names_its_entity_exact_and_masks_its_error() {
    let runtime = InProcessRuntime::new().with_handler(rules, x007);
    let mut served = TestProject::new()
        .enabling(&[RULES])
        .file("a.spec", format!("node {ID} \"N\" {{\n}}\n"))
        .serve_in(Arc::new(runtime));

    let reply = served.call_tool("specforge.validate", json!({}));

    let text = reply.to_string();
    assert!(!text.contains(KEY), "{text}");
    let validated = served.tool("specforge.validate", json!({}));
    let w148 = validated
        .as_array()
        .and_then(|all| all.iter().find(|d| d["code"] == "W148"))
        .unwrap_or_else(|| panic!("{validated}"));
    let failure = &w148["data"]["failures"][0];
    assert_eq!(failure["entity"], ID, "{w148}");
    assert_eq!(
        failure["error"],
        "custom validator validate__x007() of '@pin/rules' trapped: guest_error: cannot read ‹masked›",
        "{w148}"
    );
    assert_eq!(w148["data"]["function"], "validate__x007", "{w148}");
}

/// A migration whose hook fails answers its document in `McpError.data`, typed: the hook's error and every line its
/// diff quotes masked, the file's path exact in `file_path` and in the diff's header.
#[specforge_test_macros::test(requirement = "FEATURE-068")]
fn a_failed_migration_s_document_masks_its_prose_and_keeps_its_paths() {
    let old = format!("spec/{FOLDER}/old.spec");
    let project = TestProject::new().file(
        &old,
        format!(
            "// specforge-format: 0.9\nrequirement alpha \"Alpha {TITLE}\" {{\n  text \"t\"\n  category \"c\"\n  \
             tier v2\n}}\n"
        ),
    );
    let mut served = project.serve(&[TestExtension::named("@test/hooked").declaring(|c| {
        c.migration_hook_handler("migrate_test", |_| Err(format!("refused {KEY}")));
    })]);

    let resp = served.call_tool("specforge.migrate", json!({"dry_run": true}));

    let text = resp.to_string();
    assert!(!text.contains(KEY) && !text.contains(TITLE), "{text}");
    let error = crate::tool_errors::mcp_error(&resp);
    let data = &error["data"];
    assert_eq!(data["ok"], false, "{error}");
    let failures = data.to_string();
    assert!(failures.contains("refused ‹masked›"), "{error}");
    let diff = &data["diffs"][0];
    assert_eq!(diff["file_path"], old, "{error}");
    let unified = diff["unified_text"]
        .as_str()
        .unwrap_or_else(|| panic!("{error}"));
    assert!(
        unified.starts_with(&format!("--- a/{old}\n+++ b/{old}\n@@ ")),
        "{unified}"
    );
    assert!(unified.contains("‹masked›"), "{unified}");
}
