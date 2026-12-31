//! `specforge.json` has one publisher (D-26(4)): its settings findings (W204 for a member nothing reads) and what the
//! project reports on it (W019 for a check no loaded extension declares) go out in one list, so a `.spec` change that
//! publishes the project again never replaces the settings findings, nor they it.

use serde_json::{Value, json};
use std::time::Duration;

use crate::session::{Session, codes, uri_of};

const CONFIG: &str = r#"{"name":"p","version":"0.1.0","zz":"v","checks":{"fields":{"spec.version":["@nobody/x:file"]}}}"#;
const SPEC: &str = "behavior alpha \"Alpha\" {}\n";

/// The codes of the last list published for `uri` among `messages`.
fn last_codes(messages: &[Value], uri: &str) -> Vec<String> {
    messages
        .iter()
        .rfind(|m| m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri)
        .map(|m| {
            codes(m["params"]["diagnostics"].as_array().unwrap())
                .into_iter()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn a_spec_change_publishes_the_settings_findings_beside_the_project_s() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("spec")).unwrap();
    std::fs::write(root.join("specforge.json"), CONFIG).unwrap();
    std::fs::write(root.join("spec/a.spec"), SPEC).unwrap();
    let (mut session, _) = Session::start(Some(root)).await;
    let config = uri_of(&root.join("specforge.json"));
    let spec = uri_of(&root.join("spec/a.spec"));

    session.did_open(&config, "json", CONFIG).await;
    session.did_open(&spec, "specforge", SPEC).await;
    session
        .did_change(&spec, 2, vec![json!({ "text": format!("{SPEC}\n") })])
        .await;
    // Everything the server sends until it answers a request after the change: the change's publications included.
    session.document_symbol(&spec).await;
    // And whatever the change still sends a moment after, read up to a second answer.
    tokio::time::sleep(Duration::from_millis(300)).await;
    session.document_symbol(&spec).await;
    let seen = session.kept();
    let shown = last_codes(&seen, &config);
    assert!(
        shown.iter().any(|c| c == "W204") && shown.iter().any(|c| c == "W019"),
        "the last list for specforge.json: {shown:?}"
    );
}
