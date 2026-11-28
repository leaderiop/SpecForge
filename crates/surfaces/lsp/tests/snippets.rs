//! A keyword or field completion's snippet is the block (or member) a typed create writes (ADR 0191).

use crate::session::Session;
use serde_json::Value;
use specforge_ops::authoring::format::Place;
use specforge_ops::view::ProjectView;
use specforge_project::testing::TestProject;
use specforge_test_macros::test as spec;

/// A keyword, the id and title to fill it with, its fields' values, and the block `new` writes for them.
type Row<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str)], &'a str);

/// `@gsd/core` and its required peer.
const EXTENSIONS: [&str; 2] = ["@specforge/checks", "@gsd/core"];

/// The completion items at (`line`, `character`) of `text`, in a project that formats with `indent_width = 4`.
async fn items_at(text: &str, positions: &[(u32, u32)]) -> Vec<Vec<Value>> {
    let (mut session, uri, dir) = Session::with_extensions(&EXTENSIONS, "test.spec", text).await;
    std::fs::write(dir.path().join(".specforgefmt.toml"), "indent_width = 4\n").unwrap();
    let mut found = Vec::new();
    for &(line, character) in positions {
        let response = session.completion(&uri, line, character).await;
        found.push(response["result"].as_array().cloned().unwrap_or_default());
    }
    found
}

fn item<'a>(items: &'a [Value], label: &str) -> &'a Value {
    items
        .iter()
        .find(|i| i["label"] == label)
        .unwrap_or_else(|| panic!("no {label} in {items:?}"))
}

/// `line` with its tabstops (`$n` or `${n:default}`) replaced by `values`, in order.
fn fill_line(line: &str, values: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = line;
    let mut values = values.iter();
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let end = if tail.starts_with('{') {
            tail.find('}').map_or(tail.len(), |close| close + 1)
        } else {
            tail.chars().take_while(char::is_ascii_digit).count()
        };
        out.push_str(values.next().copied().unwrap_or(""));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// `snippet` filled in: the id and the title in its header, each field's tabstop by the field's name, the `$0` line dropped.
fn filled(snippet: &str, id: &str, title: &str, values: &[(&str, &str)]) -> String {
    let mut lines = snippet.lines();
    let mut out = vec![fill_line(lines.next().unwrap(), &[id, title])];
    for line in lines {
        if line.contains("$0") {
            continue;
        }
        let word = line.split_whitespace().next().unwrap_or("");
        match values.iter().find(|(field, _)| *field == word) {
            Some((_, value)) => out.push(fill_line(line, &[value])),
            None => out.push(line.to_string()),
        }
    }
    out.join("\n")
}

#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn a_filled_keyword_snippet_is_the_block_new_writes() {
    let rows: [Row; 3] = [
        (
            "decision",
            "D-01",
            "Use Rust",
            &[("text", "t"), ("origin", "discussed")],
            "decision D-01 \"Use Rust\" {\n    text   \"t\"\n    origin discussed\n}",
        ),
        (
            "requirement",
            "AUTH-01",
            "Login",
            &[("text", "t"), ("category", "Auth"), ("tier", "v1")],
            "requirement AUTH-01 \"Login\" {\n    text     \"t\"\n    category \"Auth\"\n    tier     v1\n}",
        ),
        (
            "phase",
            "01",
            "One",
            &[
                ("milestone", "v1.0"),
                ("slug", "one"),
                ("goal", "g"),
                ("success_criteria", "a"),
            ],
            "phase 01 \"One\" {\n    milestone        v1.0\n    slug             \"one\"\n    goal             \"g\"\n    success_criteria [\"a\"]\n}",
        ),
    ];
    let found = items_at("\n", &[(0, 0)]).await;
    for (label, id, title, values, expected) in rows {
        let snippet = item(&found[0], label)["insertText"].as_str().unwrap();
        assert_eq!(
            filled(snippet, id, title, values),
            expected,
            "{label}: {snippet}"
        );
    }
}

#[spec(requirement = "FEATURE-026")]
#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn a_field_snippet_is_the_member_set_writes() {
    let text = "milestone v1.0 \"M\" {\n    goal \"g\"\n    \n}\n\nphase 01 \"P\" {\n    milestone v1.0\n    slug      \"p\"\n    \n}\n";
    let found = items_at(text, &[(2, 4), (8, 4)]).await;

    let block = item(&found[0], "abandoned");
    assert_eq!(block["insertText"], "abandoned ${1:{\\}}", "{block}");
    assert_eq!(block["insertTextMode"], 2, "{block}");
    assert_eq!(
        item(&found[0], "delivered")["insertText"],
        "delivered \"$1\""
    );
    assert_eq!(item(&found[1], "mode")["insertText"], "mode $1");
    assert_eq!(
        item(&found[1], "depends_on")["insertText"],
        "depends_on [$1]"
    );
    assert_eq!(
        item(&found[1], "success_criteria")["insertText"],
        "success_criteria [\"$1\"]"
    );
}

/// A number field's tabstop starts at `0`, and a block that declares no members is written open with its one entry
/// slot as the tabstop. No surviving builtin offers either to complete, so an in-process `@test/numbers` declares them.
#[spec(requirement = "FEATURE-049")]
fn a_number_field_snippet_starts_at_zero_and_an_untyped_block_opens_on_its_entry() {
    use specforge_extension_sdk::prelude::{ContributionsBuilder, ExtensionMeta, FieldType};
    let runtime = specforge_wasm::testing::InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@test/numbers", "1.0.0"));
        c.kind("risk", |k| {
            k.field("rpn", |f| {
                f.field_type(FieldType::Integer);
            });
            k.field("post_mitigation", |f| {
                f.field_type(FieldType::Block);
            });
        });
        c
    });
    let text = "risk r \"R\" {\n  \n}\n";
    let dir = TestProject::new()
        .serving(runtime)
        .enabling(&["@test/numbers"])
        .file("test.spec", text);
    let project = dir.loaded();
    let found = crate::completion::complete(text, 1, 2, &ProjectView::of(&project)).1;
    let rpn = item_of(&found, "rpn");
    assert_eq!(rpn.insert_text.as_deref(), Some("rpn ${1:0}"));
    let block = item_of(&found, "post_mitigation");
    assert_eq!(
        block.insert_text.as_deref(),
        Some("post_mitigation {\n  $1\n}")
    );
    assert_eq!(
        block.insert_text_mode,
        Some(tower_lsp::lsp_types::InsertTextMode::ADJUST_INDENTATION)
    );
}

#[spec(requirement = "FEATURE-049")]
fn tabstops_follow_the_text_order() {
    let dir = TestProject::new()
        .config(|c| c["name"] = "snippets".into())
        .enabling(&EXTENSIONS)
        .files(&[
            ("test.spec", "\n"),
            (".specforgefmt.toml", "indent_width = 4\n"),
        ]);
    let project = dir.loaded();
    let view = ProjectView::of(&project);
    let place = dir.root().join("test.spec");
    let found = crate::completion::complete_at("\n", 0, 0, &view, Place::File(&place)).1;
    let decision = item_of(&found, "decision");
    assert_eq!(
        decision.insert_text.as_deref(),
        Some("decision ${1:id} \"${2:Title}\" {\n    text   \"$3\"\n    origin $4\n    $0\n}")
    );
}

fn item_of<'a>(
    items: &'a [tower_lsp::lsp_types::CompletionItem],
    label: &str,
) -> &'a tower_lsp::lsp_types::CompletionItem {
    items.iter().find(|i| i.label == label).unwrap()
}
