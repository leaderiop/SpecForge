use super::*;

/// The extensions of every project here: `@gsd/core` and its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];

#[tokio::test]
async fn e2e_completion_entity_ids() {
    let text = concat!(
        "type token \"Token\" {}\n",
        "behavior login \"Login\" {\n",
        "  types [tok]\n",
        "}\n",
    );
    let (mut client, uri) = Session::with_doc(None, "test.spec", text).await;
    // Completion inside ref list at "tok" (line 2, col 11)
    let resp = client.completion(&uri, 2, 11).await;
    let result = &resp["result"];
    assert!(!result.is_null(), "Expected completion result");
    let items = result.as_array().unwrap();
    let ids: Vec<&str> = items.iter().filter_map(|i| i["label"].as_str()).collect();
    assert!(
        ids.contains(&"token"),
        "Expected 'token' in completions, got: {ids:?}"
    );
}

#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn e2e_completion_entity_with_title() {
    let text = "type token \"Auth Token\" {}\nbehavior b \"B\" {\n  types [tok]\n}\n";
    let (mut client, uri) = Session::with_doc(None, "test.spec", text).await;
    let resp = client.completion(&uri, 2, 11).await;
    let items = resp["result"].as_array().unwrap();
    let token_item = items.iter().find(|i| i["label"] == "token");
    assert!(token_item.is_some(), "Expected token completion item");
    let detail = token_item.unwrap()["detail"].as_str().unwrap();
    assert!(
        detail.contains("Auth Token"),
        "Expected title in detail, got: {detail}"
    );
    assert!(
        detail.starts_with("type"),
        "Expected kind in detail, got: {detail}"
    );
}

#[tokio::test]
async fn e2e_completion_keywords_at_top_level() {
    let text = "requirement AUTH-01 \"A\" {}\n";
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "test.spec", text).await;
    // Completion at column 0 (top level, line start)
    let resp = client.completion(&uri, 1, 0).await;
    let result = &resp["result"];
    assert!(!result.is_null());
    let items = result.as_array().unwrap();
    let labels: Vec<&str> = items.iter().filter_map(|i| i["label"].as_str()).collect();
    assert!(
        labels.contains(&"requirement"),
        "Expected 'requirement' keyword, got: {labels:?}"
    );
    assert!(
        labels.contains(&"phase"),
        "Expected 'phase' keyword, got: {labels:?}"
    );
}

#[tokio::test]
async fn e2e_completion_no_keywords_inside_block() {
    let text = "behavior foo \"Foo\" {\n  contract \"test\"\n}\n";
    let (mut client, uri) = Session::with_doc(None, "test.spec", text).await;
    // Completion inside entity body (line 1, col 5) — character >= 2
    let resp = client.completion(&uri, 1, 5).await;
    let result = &resp["result"];
    if !result.is_null() {
        let items = result.as_array().unwrap();
        let keyword_items: Vec<&Value> = items
            .iter()
            .filter(|i| i["kind"] == 14) // CompletionItemKind::KEYWORD = 14
            .collect();
        assert!(
            keyword_items.is_empty(),
            "Expected no keyword completions inside block"
        );
    }
}

/// Completion items at (line, col) of `text`, with `@gsd/core` enabled.
async fn items_at(text: &str, line: u32, col: u32) -> Vec<Value> {
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "test.spec", text).await;
    let resp = client.completion(&uri, line, col).await;
    resp["result"].as_array().cloned().unwrap_or_default()
}

fn labels(items: &[Value]) -> Vec<&str> {
    items.iter().filter_map(|i| i["label"].as_str()).collect()
}

#[spec(requirement = "FEATURE-026")]
#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn e2e_completion_offers_the_kinds_fields_inside_a_block() {
    let items = items_at("phase 01 \"L\" {\n  \n}\n", 1, 2).await;

    let names = labels(&items);
    assert!(names.contains(&"goal"), "{names:?}");
    assert!(names.contains(&"requirements"), "{names:?}");
    let requirements = items.iter().find(|i| i["label"] == "requirements").unwrap();
    // A reference list scaffolds its brackets.
    assert_eq!(
        requirements["insertText"], "requirements [$1]",
        "{requirements}"
    );
    assert_eq!(requirements["insertTextFormat"], 2, "{requirements}");
}

#[spec(requirement = "FEATURE-026")]
#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn e2e_completion_fields_follow_the_enclosing_kind() {
    let items = items_at("requirement AUTH-01 \"U\" {\n  \n}\n", 1, 2).await;

    let names = labels(&items);
    assert!(names.contains(&"tier"), "{names:?}");
    assert!(!names.contains(&"goal"), "phase's field offered: {names:?}");
}

#[spec(requirement = "FEATURE-026")]
#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn e2e_completion_offers_no_fields_at_top_level() {
    let items = items_at("phase 01 \"L\" {\n  goal \"c\"\n}\n\n", 3, 0).await;

    let names = labels(&items);
    assert!(names.contains(&"phase"), "{names:?}");
    assert!(!names.contains(&"goal"), "{names:?}");
    assert!(!names.contains(&"tier"), "{names:?}");
}

#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn e2e_completion_offers_no_keywords_inside_a_block() {
    let items = items_at("phase 01 \"L\" {\n  \n}\n", 1, 2).await;
    assert!(!items.is_empty(), "the phase's fields are offered");

    let keywords: Vec<&Value> = items.iter().filter(|i| i["kind"] == 14).collect();
    assert!(keywords.is_empty(), "{keywords:?}");
}

#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn e2e_keyword_snippet_scaffolds_required_fields() {
    let items = items_at("\n", 0, 0).await;

    let phase = items
        .iter()
        .find(|i| i["label"] == "phase")
        .unwrap_or_else(|| panic!("no phase keyword in {items:?}"));
    assert_eq!(phase["insertTextFormat"], 2, "{phase}");
    let snippet = phase["insertText"].as_str().unwrap();
    assert!(
        snippet.starts_with("phase ${1:id} \"${2:Title}\" {\n"),
        "{snippet}"
    );
    // goal is required on a phase.
    assert!(snippet.contains("\n  goal "), "{snippet}");
    assert_eq!(phase["detail"], "@gsd/core", "{phase}");
}

#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn a_single_reference_value_completes_ids() {
    // `milestone` is a single reference of a phase, to a milestone.
    let text = concat!(
        "milestone v1.0 \"Base\" {}\n",
        "requirement AUTH-01 \"Login\" {\n  text \"x\"\n}\n",
        "phase 01 \"Child\" {\n  milestone \n}\n",
    );
    let items = items_at(text, 5, 12).await;
    let names = labels(&items);
    assert!(names.contains(&"v1.0"), "{names:?}");
    assert!(!names.contains(&"AUTH-01"), "only milestones: {names:?}");
    assert!(items.iter().all(|i| i["kind"] == 18), "{items:?}");
}

/// The completion items at `target_features [gh.is|]` (milestone's declared string list) for a client declaring
/// (or not) insert-and-replace support.
async fn scheme_ref_items(insert_replace: bool) -> Vec<Value> {
    let text = concat!(
        "ref gh.issue:42 \"Support Wasm\"\n",
        "\n",
        "milestone v1 \"Login\" {\n",
        "  goal \"x\"\n",
        "  target_features [gh.is]\n",
        "}\n",
    );
    let capabilities = json!({
        "textDocument": {"completion": {"completionItem": {"insertReplaceSupport": insert_replace}}}
    });
    let (mut client, uri, _dir, _) =
        Session::with_extensions_as(GSD, "test.spec", text, capabilities).await;
    let resp = client.completion(&uri, 4, 24).await;
    resp["result"].as_array().cloned().unwrap_or_default()
}

#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn completion_replaces_the_whole_scheme_ref_id() {
    let range = |line, start, end| json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}});
    let items = scheme_ref_items(true).await;
    let item = items
        .iter()
        .find(|i| i["label"] == "gh.issue:42")
        .unwrap_or_else(|| panic!("no ref in {items:?}"));
    // `  target_features [gh.is]`: the word starts at `g`, column 19, the cursor is at 24.
    assert_eq!(item["textEdit"]["insert"], range(4, 19, 24), "{item}");
    assert_eq!(item["textEdit"]["replace"], range(4, 19, 24), "{item}");
    assert_eq!(item["textEdit"]["newText"], "gh.issue:42", "{item}");
    assert_eq!(item["filterText"], "gh.issue:42", "{item}");

    let items = scheme_ref_items(false).await;
    let item = items.iter().find(|i| i["label"] == "gh.issue:42").unwrap();
    assert_eq!(item["textEdit"]["range"], range(4, 19, 24), "{item}");
    assert_eq!(item["textEdit"]["newText"], "gh.issue:42", "{item}");
}

/// A field its kind does not declare names nothing (ADR 0093 D11): at `refs [gh.is|]` on `@gsd/core`'s requirement,
/// which declares no `refs`, no entity ID completes.
#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn an_undeclared_field_completes_no_id() {
    let text = concat!(
        "ref gh.issue:42 \"Support Wasm\"\n",
        "\n",
        "requirement login \"Login\" {\n",
        "  text \"x\"\n",
        "  refs [gh.is]\n",
        "}\n",
    );
    let items = items_at(text, 4, 13).await;
    let names = labels(&items);
    assert!(
        !names.contains(&"gh.issue:42") && !names.contains(&"login"),
        "{names:?}"
    );
}
