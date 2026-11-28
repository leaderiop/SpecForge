use super::*;

/// The extensions of every project here: `@gsd/core` and its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];

/// Phase `01` lists `AUTH-02`, a near miss of requirement `AUTH-01`: the
/// published E003 carries a did-you-mean suggestion.
const MISSPELLED: &str = concat!(
    "milestone v1.0 \"M\" {\n}\n\n",
    "requirement AUTH-01 \"Login\" {\n  text \"t\"\n  category \"Auth\"\n  tier v1\n}\n\n",
    "phase 01 \"L\" {\n  milestone v1.0\n  slug \"l\"\n  goal \"g\"\n",
    "  requirements [AUTH-02]\n  success_criteria [\"a\", \"b\"]\n}\n",
);

/// The did-you-mean action offered on `MISSPELLED`.
async fn replacement(client: &mut Session, uri: &str) -> Value {
    let resp = client.code_action(uri, 0, 0, 16, 0).await;
    let actions = resp["result"].as_array().cloned().unwrap_or_default();
    actions
        .into_iter()
        .find(|a| a["title"] == "Replace with 'AUTH-01'")
        .unwrap_or_else(|| panic!("no did-you-mean quickfix in {resp}"))
}

#[tokio::test]
async fn e2e_code_action_quickfix_kind() {
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "auth.spec", MISSPELLED).await;
    let fix = replacement(&mut client, &uri).await;
    assert_eq!(fix["kind"], "quickfix", "{fix}");
}

#[spec(requirement = "FEATURE-059")]
#[tokio::test]
async fn e2e_did_you_mean_quickfix_from_the_published_diagnostic() {
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "auth.spec", MISSPELLED).await;
    let fix = replacement(&mut client, &uri).await;
    let edits = fix["edit"]["changes"][&uri].as_array().unwrap();
    assert_eq!(edits.len(), 1, "{fix}");
    assert_eq!(edits[0]["newText"], "AUTH-01");
    // `  requirements [AUTH-02]` is line 13; the id spans columns 16..23.
    assert_eq!(
        edits[0]["range"]["start"],
        json!({"line": 13, "character": 16})
    );
    assert_eq!(
        edits[0]["range"]["end"],
        json!({"line": 13, "character": 23})
    );
}

/// Phase `01` names milestone `v1.0`, which exists nowhere.
const DANGLING: &str = "phase 01 \"L\" {\n  milestone        v1.0\n  slug             \"l\"\n  goal             \"g\"\n  success_criteria [\"a\", \"b\"]\n}\n";

async fn stub_action(uri: &str, client: &mut Session) -> Value {
    let resp = client.code_action(uri, 0, 0, 6, 0).await;
    resp["result"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .find(|a| a["kind"] == "refactor")
        .unwrap_or_else(|| panic!("no stub action in {resp}"))
}

#[spec(requirement = "FEATURE-008")]
#[spec(requirement = "FEATURE-024")]
#[tokio::test]
async fn e2e_stub_offered_for_a_dangling_reference() {
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "auth.spec", DANGLING).await;
    let action = stub_action(&uri, &mut client).await;
    assert_eq!(action["title"], "Create milestone stub for v1.0");
}

#[spec(requirement = "FEATURE-008")]
#[spec(requirement = "FEATURE-024")]
#[tokio::test]
async fn e2e_stub_kind_comes_from_the_enclosing_field() {
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "auth.spec", DANGLING).await;
    let action = stub_action(&uri, &mut client).await;
    let edit = &action["edit"]["changes"][&uri][0];
    // `milestone` targets the milestone kind.
    assert!(
        edit["newText"]
            .as_str()
            .unwrap()
            .contains("milestone v1.0 \"v1.0\" {"),
        "{edit}"
    );
}

#[spec(requirement = "FEATURE-008")]
#[spec(requirement = "FEATURE-024")]
#[tokio::test]
async fn e2e_stub_is_appended_to_the_file() {
    let (mut client, uri, _dir) = Session::with_extensions(GSD, "auth.spec", DANGLING).await;
    let action = stub_action(&uri, &mut client).await;
    let edit = &action["edit"]["changes"][&uri][0];
    // The file has 6 lines; the stub goes after them.
    assert_eq!(edit["range"]["start"], json!({"line": 6, "character": 0}));
    assert_eq!(edit["range"]["end"], json!({"line": 6, "character": 0}));
    assert!(
        edit["newText"].as_str().unwrap().starts_with('\n'),
        "{edit}"
    );
}
