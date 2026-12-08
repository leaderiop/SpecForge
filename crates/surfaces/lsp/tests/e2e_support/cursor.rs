//! What the entity under a cursor is, and what completes there, over a
//! project with `@gsd/core`.

use super::*;

/// A ref, the requirement its ID's middle word spells, and a milestone
/// listing the ref in its declared string list (with a `[` inside a string before it).
const MAIN: &str = concat!(
    "ref gh.issue:42 \"Support Wasm\"\n",
    "\n",
    "requirement issue \"Issue tracking\" {\n",
    "  text \"tracks issues\"\n",
    "}\n",
    "\n",
    "milestone login \"Login\" {\n",
    "  goal \"see [docs\"\n",
    "  target_features [gh.issue:42]\n",
    "}\n",
);

/// Entity IDs written in a comment and in a string.
const PROSE: &str = concat!(
    "requirement issue \"Issue tracking\" {\n",
    "  text \"tracks issues\"\n",
    "}\n",
    "\n",
    "requirement login \"Login\" {\n",
    "  text \"x\"\n",
    "}\n",
    "\n",
    "requirement delta \"Delta\" {\n",
    "  // see issue for the details\n",
    "  description \"reuses login and the text field\"\n",
    "}\n",
);

/// Two bodies that differ only by a `[` inside a string.
const COMP: &str = concat!(
    "requirement alpha \"Alpha\" {\n",
    "  text \"see [docs\"\n",
    "  \n",
    "}\n",
    "\n",
    "requirement beta \"Beta\" {\n",
    "  text \"see docs\"\n",
    "  \n",
    "}\n",
    "\n",
);

/// A nested block declaring members, then a string being typed.
const NEST: &str = concat!(
    "milestone eps \"Eps\" {\n",
    "  abandoned {\n",
    "    \n",
    "  }\n",
    "  goal \"the \"\n",
    "}\n",
);

/// The (line, UTF-16 character) of the `nth` occurrence of `needle` in
/// `text`, plus `offset` characters.
fn pos(text: &str, needle: &str, nth: usize, offset: u32) -> (u32, u32) {
    let at = text
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("no {needle:?} #{nth}"))
        .0;
    let before = &text[..at];
    let line = before.matches('\n').count() as u32;
    let column = before.rsplit('\n').next().unwrap_or("");
    (line, column.encode_utf16().count() as u32 + offset)
}

/// A server over `text` as `file`, in a project with `@gsd/core`.
async fn open(file: &str, text: &str) -> (Session, String, tempfile::TempDir) {
    Session::with_extensions(&["@specforge/checks", "@gsd/core"], file, text).await
}

/// The hover's markdown at a position, or "" when there is none.
async fn hover_text(client: &mut Session, uri: &str, (line, character): (u32, u32)) -> String {
    let resp = client.hover(uri, line, character).await;
    resp["result"]["contents"]["value"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// The completion items at a position.
async fn items(client: &mut Session, uri: &str, line: u32, character: u32) -> Vec<Value> {
    let resp = client.completion(uri, line, character).await;
    resp["result"].as_array().cloned().unwrap_or_default()
}

#[spec(requirement = "FEATURE-111")]
#[tokio::test]
async fn prepare_rename_answers_a_ref_id() {
    let (mut client, uri, _dir) = open("main.spec", MAIN).await;
    let resp = client.rename_range_at(&uri, 0, 7).await;
    let range = &resp["result"];
    assert_eq!(
        (
            range["start"]["line"].as_u64(),
            range["start"]["character"].as_u64(),
            range["end"]["line"].as_u64(),
            range["end"]["character"].as_u64()
        ),
        (Some(0), Some(4), Some(0), Some(15)),
        "{resp}"
    );
}

#[spec(requirement = "INVARIANT-012")]
#[tokio::test]
async fn a_scheme_ref_id_names_its_ref() {
    let (mut client, uri, _dir) = open("main.spec", MAIN).await;
    // On the ref's item in a list, and on its own declaration.
    for at in [(8, 23), (0, 7)] {
        let value = hover_text(&mut client, &uri, at).await;
        assert!(value.contains("**ref** `gh.issue:42`"), "{at:?}: {value}");
        let resp = client.goto_definition(&uri, at.0, at.1).await;
        let start = &resp["result"]["range"]["start"];
        assert_eq!(
            (start["line"].as_u64(), start["character"].as_u64()),
            (Some(0), Some(4)),
            "{at:?}: {resp}"
        );
    }
}

/// A field its kind does not declare names nothing (ADR 0093 D11): `@gsd/core`'s requirement declares no `refs`, so
/// the scheme ref ID written there is no reference, and hover and go-to-definition name nothing on it.
#[spec(requirement = "INVARIANT-012")]
#[tokio::test]
async fn an_undeclared_fields_scheme_ref_id_names_nothing() {
    let text = concat!(
        "ref gh.issue:42 \"Support Wasm\"\n",
        "\n",
        "requirement login \"Login\" {\n",
        "  text \"x\"\n",
        "  refs [gh.issue:42]\n",
        "}\n",
    );
    let (mut client, uri, _dir) = open("main.spec", text).await;
    let at = pos(text, "gh.issue:42]", 0, 2);
    let value = hover_text(&mut client, &uri, at).await;
    assert!(!value.contains("**ref**"), "{at:?}: {value}");
    let resp = client.goto_definition(&uri, at.0, at.1).await;
    assert!(resp["result"].is_null(), "{at:?}: {resp}");
}

/// The (line, UTF-16 character) of byte `offset` of `text`.
fn position_of(text: &str, offset: usize) -> (u32, u32) {
    let before = &text[..offset];
    let line = before.matches('\n').count() as u32;
    let column = before.rsplit('\n').next().unwrap_or("");
    (line, column.encode_utf16().count() as u32)
}

/// Whether a hover shows an entity's section (`**kind** `id``).
fn names_an_entity(hover: &str) -> bool {
    entity_in(hover).is_some()
}

/// The entity a hover's header names: the first `` `id` `` after
/// `**kind**`.
fn entity_in(hover: &str) -> Option<&str> {
    let after = &hover[hover.find("** `")? + 4..];
    Some(&after[..after.find('`')?])
}

#[spec(requirement = "INVARIANT-012")]
#[tokio::test]
async fn words_in_prose_name_no_entity() {
    let (mut client, uri, _dir) = open("prose.spec", PROSE).await;
    for at in [pos(PROSE, "issue for", 0, 1), pos(PROSE, "login and", 0, 1)] {
        let value = hover_text(&mut client, &uri, at).await;
        assert!(!names_an_entity(&value), "{at:?}: {value}");
        let resp = client.goto_definition(&uri, at.0, at.1).await;
        assert!(resp["result"].is_null(), "{at:?}: {resp}");
    }
}

/// A string spanning lines whose second line names an entity.
const MULTI: &str = concat!(
    "requirement issue \"Issue tracking\" {\n",
    "  text \"tracks issues\"\n",
    "}\n",
    "\n",
    "requirement login \"Login\" {\n",
    "  text \"first line\n",
    "  mentions issue and ends\"\n",
    "}\n",
);

#[spec(requirement = "INVARIANT-012")]
#[tokio::test]
async fn words_in_a_multi_line_string_name_no_entity() {
    let (mut client, uri, _dir) = open("multi.spec", MULTI).await;
    let at = pos(MULTI, "issue and", 0, 1);
    let value = hover_text(&mut client, &uri, at).await;
    assert!(!names_an_entity(&value), "{value}");
    let resp = client.goto_definition(&uri, at.0, at.1).await;
    assert!(resp["result"].is_null(), "{resp}");
}

#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn field_help_answers_on_a_field_name_only() {
    let text = PROSE.replace(
        "  description \"reuses",
        "  text \"x\"\n  description \"reuses",
    );
    let (mut client, uri, _dir) = open("prose.spec", &text).await;
    let value = hover_text(&mut client, &uri, pos(&text, "text field", 0, 1)).await;
    assert!(!value.contains("**`text`**"), "{value}");
    let value = hover_text(&mut client, &uri, pos(&text, "text \"x\"", 1, 1)).await;
    assert!(value.contains("**`text`**"), "{value}");
}

/// A project of `files` with `@gsd/core`, served, every file open: the
/// client, the directory, and each file's URI and text.
async fn open_project(
    files: &[(&str, &str)],
) -> (
    Session,
    specforge_project::testing::TestProject,
    Vec<(String, String)>,
) {
    let dir = specforge_project::testing::TestProject::new()
        .config(|c| c["name"] = "test".into())
        .enabling(&["@specforge/checks", "@gsd/core"])
        .files(files);
    let root = dir.root().to_str().unwrap();
    let (mut client, _) = Session::launch(Some(root), json!({})).await;
    client
        .wait_for_notification("window/logMessage", 5000)
        .await;
    client
        .wait_for_notification("window/logMessage", 5000)
        .await;
    let mut opened = Vec::new();
    for (name, text) in files {
        let uri = tower_lsp::lsp_types::Url::from_file_path(dir.root().join(name))
            .unwrap()
            .to_string();
        client.did_open(&uri, "specforge", text).await;
        client
            .wait_for_notification("textDocument/publishDiagnostics", 5000)
            .await;
        opened.push((uri, text.to_string()));
    }
    (client, dir, opened)
}

/// The text a definition answer selects, in the files of `opened`; `None`
/// for no answer or an empty selection (a file's start).
fn selected<'a>(resp: &Value, opened: &'a [(String, String)]) -> Option<&'a str> {
    let result = &resp["result"];
    let uri = result["uri"].as_str()?;
    let (_, text) = opened.iter().find(|(u, _)| u == uri)?;
    let range = &result["range"];
    let line = |end: &str| range[end]["line"].as_u64().unwrap() as usize;
    let character = |end: &str| range[end]["character"].as_u64().unwrap() as usize;
    if line("start") != line("end") {
        return None;
    }
    let line_text = text.lines().nth(line("start"))?;
    let selection = &line_text[character("start")..character("end")];
    (!selection.is_empty()).then_some(selection)
}

/// Entity IDs written in a comment, a string, a `use` binding and an enum
/// value, beside the entities they spell.
const PROSE_ONLY: &str = concat!(
    "use { token } from \"types/core\"\n",
    "\n",
    "requirement delta \"Delta\" {\n",
    "  // see issue for the details\n",
    "  description \"reuses login and the text field\"\n",
    "  tier v2\n",
    "  refs [gh.issue:42]\n",
    "}\n",
    "\n",
    "milestone v2 \"V2\" {}\n",
);

const CORE: &str = "milestone token \"Token\" {}\n";

#[spec(requirement = "INVARIANT-012")]
#[tokio::test]
async fn hover_and_definition_resolve_the_same_entity_everywhere() {
    let (mut client, _dir, opened) = open_project(&[
        ("main.spec", MAIN),
        ("prose.spec", PROSE_ONLY),
        ("types/core.spec", CORE),
    ])
    .await;
    let mut named = 0;
    for (uri, text) in opened.clone() {
        let mut ends: Vec<usize> = specforge_parser::lex::lex(&text)
            .into_iter()
            .flat_map(|l| [l.start, l.end])
            .collect();
        ends.dedup();
        for offset in ends {
            let at = position_of(&text, offset);
            let hover = hover_text(&mut client, &uri, at).await;
            let resp = client.goto_definition(&uri, at.0, at.1).await;
            assert_eq!(
                entity_in(&hover),
                selected(&resp, &opened),
                "{uri} {at:?}: {hover} / {resp}"
            );
            named += usize::from(entity_in(&hover).is_some());
        }
    }
    assert!(named > 10, "only {named} positions name an entity");
}

#[spec(requirement = "INVARIANT-012")]
#[tokio::test]
async fn an_enum_value_names_no_entity() {
    let text = "requirement b \"B\" {\n  tier v2\n}\n\nmilestone v2 \"V2\" {}\n";
    let (mut client, uri, _dir) = open("enum.spec", text).await;
    let at = pos(text, "v2\n", 0, 1);
    let value = hover_text(&mut client, &uri, at).await;
    assert!(!names_an_entity(&value), "{value}");
    let resp = client.goto_definition(&uri, at.0, at.1).await;
    assert!(resp["result"].is_null(), "{resp}");
}

#[spec(requirement = "FEATURE-046")]
#[tokio::test]
async fn a_use_binding_names_its_entity() {
    let main = "use { token } from \"types/core\"\n\nrequirement b \"B\" {}\n";
    let (mut client, _dir, opened) =
        open_project(&[("main.spec", main), ("types/core.spec", CORE)]).await;
    let uri = &opened[0].0;
    let resp = client.goto_definition(uri, 0, 7).await;
    assert_eq!(selected(&resp, &opened), Some("token"), "{resp}");
    assert!(
        resp["result"]["uri"]
            .as_str()
            .is_some_and(|u| u.ends_with("types/core.spec")),
        "{resp}"
    );
    let value = hover_text(&mut client, uri, (0, 7)).await;
    assert_eq!(entity_in(&value), Some("token"), "{value}");
    // The path goes to the file, as on any other place of the statement.
    let resp = client.goto_definition(uri, 0, 22).await;
    let result = &resp["result"];
    assert!(
        result["uri"]
            .as_str()
            .is_some_and(|u| u.ends_with("types/core.spec")),
        "{resp}"
    );
    assert_eq!(result["range"]["start"]["line"], 0, "{resp}");
    assert_eq!(result["range"]["start"]["character"], 0, "{resp}");
}

#[spec(requirement = "FEATURE-026")]
#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn a_bracket_in_a_string_keeps_field_completion() {
    let (mut client, uri, _dir) = open("comp.spec", COMP).await;
    let found = items(&mut client, &uri, 2, 2).await;
    assert!(!found.is_empty());
    assert!(found.iter().all(|i| i["kind"] == 5), "{found:?}");
    assert!(found.iter().any(|i| i["label"] == "category"), "{found:?}");
    // The same answer as the body without the `[`.
    let beta = items(&mut client, &uri, 7, 2).await;
    let labels =
        |items: &[Value]| -> Vec<String> { items.iter().map(|i| i["label"].to_string()).collect() };
    assert_eq!(labels(&found), labels(&beta));
}

#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn define_is_not_offered() {
    let (mut client, uri, _dir) = open("comp.spec", COMP).await;
    let found = items(&mut client, &uri, 10, 0).await;
    assert!(found.iter().any(|i| i["label"] == "use"), "{found:?}");
    assert!(!found.iter().any(|i| i["label"] == "define"), "{found:?}");
}

#[spec(requirement = "FEATURE-026")]
#[spec(requirement = "FEATURE-049")]
#[tokio::test]
async fn a_nested_block_completes_its_members_and_a_string_nothing() {
    let (mut client, uri, _dir) = open("nest.spec", NEST).await;
    // The block's own members, not the milestone's fields.
    let found = items(&mut client, &uri, 2, 4).await;
    let labels: Vec<&str> = found.iter().filter_map(|i| i["label"].as_str()).collect();
    assert_eq!(labels, ["reason", "ruled_by", "at"], "{found:?}");
    assert!(items(&mut client, &uri, 4, 12).await.is_empty());
}
