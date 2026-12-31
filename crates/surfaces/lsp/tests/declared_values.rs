//! An allowed value an editor completes is written as it was declared and shown through the display door (D-34(1)): an
//! editor given no text to write writes the label, which is masked and escaped.

use serde_json::json;
use specforge_extension_sdk::DeclaredCategory;
use specforge_lsp::display::Shown;
use tower_lsp::lsp_types::{CompletionResponse, CompletionTextEdit, Position};

use crate::served::Served;

const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
const ODD: &str = "x\ny\u{202e}";
/// What a `.spec` file can hold of it: an allowed value of a field that it cannot hold does not load (D-35(7)).
const LINES: &str = "x\ny";

/// What completion at `at` of `file`, open with `text`, shows and writes, as the editor is answered.
fn completed(file: &str, text: &str, at: Position) -> Vec<(String, String)> {
    let mut served = Served::new(&[("a.spec", "card c \"C\" {\n}\n")])
        .extension("@t/v", |c| {
            c.raw_category(
                DeclaredCategory::Entities,
                json!([{"name": "card", "keyword": "card", "testable": false, "singleton": false,
                    "supports_verify": false, "has_body_parser": false, "open_fields": false,
                    "fields": [{"name": "tone", "field_type": "enum", "enum_values": [KEY, LINES]}]}]),
            );
            c.raw_category(
                DeclaredCategory::Settings,
                json!([{"kind": "setting", "name": "tone", "field_type": "enum", "enum_values": [KEY, ODD]}]),
            );
        })
        .open(&["a.spec"]);
    let uri = served.uri(file);
    served.open_document(&uri, text);
    let state = served.state();
    let answer = specforge_lsp::answers::completion(&state, &uri, at).held();
    let Some(CompletionResponse::Array(items)) = answer else {
        panic!("{answer:?}")
    };
    items
        .into_iter()
        .map(|item| {
            let written = match item.text_edit {
                Some(CompletionTextEdit::Edit(edit)) => Some(edit.new_text),
                Some(CompletionTextEdit::InsertAndReplace(edit)) => Some(edit.new_text),
                None => item.insert_text,
            };
            // With no text to write an editor writes the label.
            (item.label.clone(), written.unwrap_or(item.label))
        })
        .collect()
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_declared_value_is_written_exact_and_shown_held() {
    let spec = completed(
        "a.spec",
        "card c \"C\" {\n  tone \n}\n",
        Position::new(1, 7),
    );
    assert_eq!(
        spec,
        [
            ("‹masked›".to_string(), KEY.to_string()),
            (r"x\ny".to_string(), r#""x\ny""#.to_string()),
        ]
    );
    let setting = completed(
        "specforge.json",
        "{\n  \"settings\": {\n    \"@t/v\": {\n      \"tone\": \n    }\n  }\n}\n",
        Position::new(3, 14),
    );
    assert_eq!(
        setting,
        [
            ("\"‹masked›\"".to_string(), json!(KEY).to_string()),
            // `specforge.json` holds the character as its JSON escape, which reads back as the value.
            (r#""x\ny\u202e""#.to_string(), r#""x\ny\u202e""#.to_string()),
        ]
    );
}
