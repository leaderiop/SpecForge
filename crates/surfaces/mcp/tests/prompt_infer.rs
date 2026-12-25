//! The infer prompt over a served environment, through `prompts/get`: its
//! scopes, guides, plan paging and refusals.

use crate::support::*;
use serde_json::{Value, json};
use specforge_extension_sdk::prelude::*;
use specforge_mcp::McpServer;
use specforge_project::testing::{item, stored_items};
use specforge_test::prelude::*;

/// The infer prompt's reply for `arguments`.
fn infer(server: &mut McpServer, arguments: Value) -> Value {
    get_prompt(server, "specforge://prompts/infer", arguments)
}

/// The test extension, `@specforge/test`, declaring `kind_name` with
/// `guide` and a `description` string field.
fn test_extension(kind_name: &str, guide: Option<&str>) -> TestExtension {
    let (kind_name, guide) = (kind_name.to_string(), guide.map(str::to_string));
    TestExtension::named("@specforge/test").declaring(move |c| {
        c.kind(&kind_name, |k| {
            k.description(&format!("A test {kind_name} entity"));
            if let Some(guide) = &guide {
                k.inference_guide(guide);
            }
            k.field("description", |f| {
                f.field_type(FieldType::String).description("A description");
            });
        });
    })
}

/// An initialized server over an empty project serving the test
/// extension, which declares `kind_name` with `guide`.
fn make_state_with_kind(kind_name: &str, guide: Option<&str>) -> Served {
    TestProject::new().serve(&[test_extension(kind_name, guide)])
}

/// As [`make_state_with_kind`] for `behavior`, the project declaring the
/// behavior `my_behavior` (test.spec).
fn state_with_my_behavior() -> Served {
    TestProject::new()
        .file("test.spec", "behavior my_behavior {\n}\n")
        .serve(&[test_extension("behavior", Some("guide text"))])
}

/// A served project with `count` Rust sources under `src/`, each with an
/// item fact a `rust-source` store holds.
fn plan_state_with_sources(count: usize) -> Served {
    let project = (0..count).fold(TestProject::new(), |project, i| {
        project.file(&format!("src/mod_{i:02}.rs"), "fn stub() {}\n")
    });
    let facts = (0..count)
        .map(|i| {
            let file = format!("src/mod_{i:02}.rs");
            item(
                &format!("rust:p::mod_{i:02}::stub"),
                &file,
                1,
                "function",
                "private",
                "stub",
            )
        })
        .collect();
    stored_items(project.root(), "rust-source", facts);
    project.serve(&[
        test_extension("behavior", Some("guide text")),
        TestExtension::items(),
    ])
}

fn plan_payload(server: &mut McpServer, arguments: Value) -> Value {
    prompt_payload(&infer(server, arguments))
}

/// Kinds are keywords, matched exactly: `kind:Behavior` is refused, and the
/// suggestion names the kind (ADR 0015 "Query" Q3).
#[specforge_test(requirement = "FEATURE-053")]
fn kind_scope_is_exact_and_suggests_the_kind() {
    let mut state = state_with_my_behavior();
    let resp = infer(&mut state, json!({"scope": "kind:Behavior"}));
    let data = &resp["error"]["data"];
    assert_eq!(resp["error"]["code"], -32602, "{resp}");
    assert_eq!(data["message"], "unknown entity kind 'Behavior'", "{resp}");
    assert_eq!(data["argument"], "scope");
    assert_eq!(data["data"]["suggestion"], "did you mean 'behavior'?");
}

/// An extension keyword written with a capital is listed as declared: the
/// entities of that kind are found and the example is written with the
/// keyword the language accepts.
#[specforge_test(requirement = "FEATURE-053")]
fn a_capitalized_keyword_is_kept_as_declared() {
    let mut state = TestProject::new()
        .file("d.spec", "ADR pick_db {\n}\n")
        .serve(&[test_extension("ADR", Some("g"))]);
    let resp = infer(&mut state, json!({"scope": "kind:ADR"}));
    let content: Value = prompt_payload(&resp);
    assert_eq!(
        content["existing_entity_ids"],
        json!(["pick_db"]),
        "{content}"
    );
    assert!(
        content["example"]
            .as_str()
            .unwrap()
            .starts_with("ADR example_ADR"),
        "{content}"
    );
}

#[test]
fn the_overview_renders_the_guide() {
    let mut state = make_state_with_kind("behavior", Some("Look for public functions"));
    let content = prompt_payload(&infer(&mut state, json!({})));
    assert_eq!(content["installed_extensions"][0], "@specforge/test");
    assert_eq!(
        content["kinds"][0]["inference_guide"],
        "Look for public functions"
    );
    assert_eq!(content["kinds"][0]["extension"], "@specforge/test");
    assert!(
        content["output_format"]
            .as_str()
            .unwrap()
            .contains("a `file` under the ./ directory"),
        "{content}"
    );
    assert!(content["validation"].is_string(), "{content}");
}

/// A scope the prompt does not know is refused on `scope`, naming the five it knows.
#[specforge_test(requirement = "FEATURE-053")]
fn an_unknown_scope_is_refused_on_scope() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    for scope in [
        "unknown:value",
        "kinds:behavior",
        "Kind:behavior",
        "Plan",
        "workflows",
    ] {
        let resp = infer(&mut state, json!({"scope": scope}));
        assert_eq!(resp["error"]["code"], -32602, "{scope}: {resp}");
        let data = &resp["error"]["data"];
        assert_eq!(data["argument"], "scope", "{scope}: {resp}");
        assert_eq!(data["code"], "invalid_input", "{scope}: {resp}");
        let message = resp["error"]["message"].as_str().unwrap();
        assert!(
            message.starts_with(&format!("unknown scope '{scope}'")),
            "{message}"
        );
        for known in ["kind:<name>", "file:<path>", "plan", "workflow"] {
            assert!(message.contains(known), "{known} in {message}");
        }
    }
}

/// No scope, an empty scope and `overview` each answer the guides of the kinds an agent infers.
#[specforge_test(requirement = "FEATURE-053")]
fn the_overview_is_no_scope_or_its_own_name() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    for arguments in [
        json!({}),
        json!({"scope": "overview"}),
        json!({"scope": ""}),
    ] {
        let content = prompt_payload(&infer(&mut state, arguments.clone()));
        assert_eq!(content["scope"], "overview", "{arguments}: {content}");
        assert!(content.get("installed_extensions").is_some(), "{content}");
    }
}

#[test]
fn empty_kind_scope_returns_error() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(&mut state, json!({"scope": "kind:"}));
    assert_eq!(resp["error"]["code"], -32602, "{resp}");
    assert_eq!(resp["error"]["data"]["argument"], "scope");
}

#[test]
fn unknown_kind_returns_error() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(&mut state, json!({"scope": "kind:nonexistent"}));
    assert_eq!(resp["error"]["code"], -32602, "{resp}");
    let text = resp["error"]["message"].as_str().unwrap();
    assert!(
        text.contains("nonexistent"),
        "Error should name the unknown kind: {text}"
    );
}

#[test]
fn unknown_kind_names_the_closest_installed_kind() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(&mut state, json!({"scope": "kind:behaviour"}));
    let data = &resp["error"]["data"];
    assert_eq!(data["message"], "unknown entity kind 'behaviour'", "{resp}");
    assert_eq!(data["code"], "invalid_input");
    assert_eq!(data["argument"], "scope");
    assert_eq!(data["data"]["suggestion"], "did you mean 'behavior'?");
}

#[test]
fn empty_file_scope_returns_error() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(&mut state, json!({"scope": "file:"}));
    assert_eq!(resp["error"]["code"], -32602, "{resp}");
    assert_eq!(resp["error"]["data"]["argument"], "scope");
}

#[specforge_test(requirement = "FEATURE-064")]
fn an_empty_file_scope_is_refused_as_an_empty_source_path_is() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let data = &infer(&mut state, json!({"scope": "file:"}))["error"]["data"];
    assert_eq!(
        (&data["code"], &data["argument"], &data["message"]),
        (
            &json!("invalid_input"),
            &json!("scope"),
            &json!("'' names no file: a source file is named from the project root")
        ),
        "{data}"
    );
}

#[test]
fn plan_scope_returns_kind_priorities() {
    let mut state = state_with_my_behavior();
    let resp = infer(&mut state, json!({"scope": "plan"}));
    let content: Value = prompt_payload(&resp);
    assert_eq!(content["scope"], "plan");
    let priorities = content["kind_priorities"].as_array().unwrap();
    assert!(!priorities.is_empty());
    // Kinds with no entity come first: the one kind of the test extension
    // that has an entity is last.
    let last = priorities.last().unwrap();
    assert_eq!(last["kind"], "behavior");
    assert_eq!(last["existing_count"], 1);
}

#[test]
fn plan_scope_respects_target_directory() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(
        &mut state,
        json!({"scope": "plan", "target_spec_directory": "specs/"}),
    );
    let content: Value = prompt_payload(&resp);
    assert_eq!(content["target_spec_directory"], "specs/");
}

#[test]
fn plan_scope_includes_progress() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(&mut state, json!({"scope": "plan"}));
    let content: Value = prompt_payload(&resp);
    assert!(content["progress"]["files_total"].is_number());
}

#[test]
fn plan_scope_without_item_facts_says_how_to_get_them() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(&mut state, json!({"scope": "plan"}));
    let instruction = resp["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(
        instruction.starts_with("No item facts locate a source file: load a source pack"),
        "{instruction}"
    );
    assert_eq!(prompt_payload(&resp)["progress"]["files_total"], 0);
}

#[specforge_test(requirement = "FEATURE-054")]
fn workflow_scope_returns_protocol() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(&mut state, json!({"scope": "workflow"}));
    let instruction = resp["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{resp}"));
    assert!(instruction.contains("Start Session"));
    assert!(instruction.contains("mark_analyzed"));
    assert!(instruction.contains("End Session"));
    assert!(instruction.contains("Retry Pattern"));
    assert!(
        instruction.contains("`specforge.validate`"),
        "{instruction}"
    );
}

#[specforge_test(requirement = "FEATURE-054")]
fn the_infer_prompt_creates_entities_with_the_edit_tool() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    for arguments in [
        json!({}),
        json!({"scope": "plan"}),
        json!({"scope": "workflow"}),
    ] {
        let resp = infer(&mut state, arguments.clone());
        let mut text = resp["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{resp}"))
            .to_string();
        let content = prompt_payload(&resp);
        for field in ["output_format", "validation"] {
            text.push_str(content[field].as_str().unwrap_or_default());
        }
        assert!(text.contains("specforge.edit"), "{arguments}: {text}");
        for written in [
            "Write .spec",
            "write .spec",
            "writing .spec",
            "Write a `.spec`",
            "fix the .spec",
        ] {
            assert!(!text.contains(written), "{arguments}: {text}");
        }
        if arguments["scope"] == "workflow" {
            assert!(content["tools"].to_string().contains("specforge.edit"));
        }
    }
}

#[specforge_test(requirement = "FEATURE-054")]
fn workflow_scope_lists_tools_and_kinds() {
    let mut state = make_state_with_kind("behavior", Some("guide text"));
    let resp = infer(&mut state, json!({"scope": "workflow"}));
    let content: Value = prompt_payload(&resp);
    assert_eq!(
        content["tools"],
        json!([
            "specforge.infer_session",
            "specforge.infer_progress",
            "specforge.edit",
            "specforge.validate",
            "specforge.query",
            "specforge.search",
            "specforge.schema"
        ])
    );
    let kinds = content["installed_kinds"].as_array().unwrap();
    assert!(kinds.contains(&Value::from("behavior")));
}

/// The test extension declaring `widget`, a kind an agent writes, `ledger`, which only a person writes (ADR 0289),
/// `journal`, a record of the work no agent infers from a codebase (ADR 0397 D8), `seal`, a person's record, which
/// reads as the record, and `gauge`, facts a collector writes (ADR 0327).
fn widget_ledger_and_journal() -> TestExtension {
    TestExtension::named("@specforge/test").declaring(|c| {
        c.kind("widget", |k| {
            k.description("A test widget entity");
        });
        c.kind("ledger", |k| {
            k.description("A test ledger entity a person writes")
                .human();
        });
        c.kind("journal", |k| {
            k.description("A test journal entity: a record of the work, which no agent infers")
                .never_inferred();
        });
        c.kind("seal", |k| {
            k.description("A test seal entity: a person's record")
                .human()
                .never_inferred();
        });
        c.kind("gauge", |k| {
            k.description("A test gauge fact a collector writes")
                .collected(&["g"]);
        });
    })
}

/// Why the guide says no agent infers a record of the work, and a collector's facts.
const RECORD: &str = "records of the work, written by their extension's commands";
const FACTS: &str = "facts a collector writes with `specforge collect`, never a spec file";

#[specforge_test(requirement = "FEATURE-054")]
fn the_workflow_names_the_kinds_an_agent_infers() {
    for (mut state, inferred_kinds, installed_kinds) in [
        (
            TestProject::new().serve(&[widget_ledger_and_journal()]),
            vec!["widget"],
            // Every installed kind but a collector's, whose facts are no spec file's.
            vec!["widget", "ledger", "journal", "seal"],
        ),
        (TestProject::new().serve(&[]), vec![], vec![]),
    ] {
        let resp = infer(&mut state, json!({"scope": "workflow"}));
        let instruction = resp["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{resp}"));
        let line = instruction
            .lines()
            .find(|line| line.starts_with("2. Identify entities"))
            .unwrap_or_else(|| panic!("{instruction}"));
        let payload = prompt_payload(&resp)["installed_kinds"].clone();
        let installed: Vec<&str> = payload
            .as_array()
            .unwrap_or_else(|| panic!("{resp}"))
            .iter()
            .map(|kind| kind.as_str().unwrap())
            .collect();
        // The fixture serves exactly these kinds, so the empty case below is the one tested.
        assert_eq!(installed, installed_kinds, "{payload}");
        // The names between backticks: every odd piece of the line split at them.
        let named: Vec<&str> = line.split('`').skip(1).step_by(2).collect();
        assert_eq!(named, inferred_kinds, "{line}\n{payload}");
        if inferred_kinds.is_empty() {
            assert!(
                line.contains(
                    "no installed kind is one an agent infers from the codebase; add an extension"
                ),
                "{line}"
            );
        }
    }
}

/// The `kind` of each object in `list`.
fn kind_names(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap_or_else(|| panic!("{list}"))
        .iter()
        .map(|kind| kind["kind"].as_str().unwrap())
        .collect()
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_overview_names_the_kinds_no_agent_infers_apart() {
    let mut state = TestProject::new().serve(&[widget_ledger_and_journal()]);
    let resp = infer(&mut state, json!({}));
    let payload = prompt_payload(&resp);
    assert_eq!(kind_names(&payload["kinds"]), ["widget"], "{payload}");
    assert_eq!(
        kind_names(&payload["not_inferred"]),
        ["ledger", "journal", "seal", "gauge"],
        "{payload}"
    );
    let whys: Vec<&str> = payload["not_inferred"]
        .as_array()
        .unwrap()
        .iter()
        .map(|kind| kind["why"].as_str().unwrap())
        .collect();
    assert_eq!(
        whys,
        ["only a person writes them", RECORD, RECORD, FACTS],
        "{payload}"
    );
    let instruction = resp["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(instruction.contains("not_inferred"), "{instruction}");
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_kind_scope_of_a_record_asks_for_no_inference() {
    let mut state = TestProject::new().serve(&[widget_ledger_and_journal()]);
    let resp = infer(&mut state, json!({"scope": "kind:journal"}));
    let payload = prompt_payload(&resp);
    assert_eq!(payload["kind"], "journal", "{payload}");
    assert_eq!(payload["not_inferred"], RECORD);
    let instruction = resp["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(
        instruction.starts_with("Agents do not infer 'journal' entities"),
        "{instruction}"
    );
    assert!(!instruction.contains("You are inferring"), "{instruction}");

    // A person's record reads as the record; a collector's kind is no kind to infer either.
    for (kind, why) in [("seal", RECORD), ("gauge", FACTS)] {
        let resp = infer(&mut state, json!({"scope": format!("kind:{kind}")}));
        assert_eq!(prompt_payload(&resp)["not_inferred"], why, "{resp}");
        let instruction = resp["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap();
        assert!(
            instruction.starts_with(&format!(
                "Agents do not infer '{kind}' entities from a codebase: {why}."
            )),
            "{instruction}"
        );
    }

    let widget = prompt_payload(&infer(&mut state, json!({"scope": "kind:widget"})));
    assert!(widget.get("not_inferred").is_none(), "{widget}");
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_file_scope_and_the_plan_leave_out_the_kinds_no_agent_infers() {
    let mut state = TestProject::new()
        .file("src/w.rs", "pub fn w() {}\n")
        .serve(&[widget_ledger_and_journal()]);
    let file = prompt_payload(&infer(&mut state, json!({"scope": "file:src/w.rs"})));
    assert_eq!(kind_names(&file["kinds"]), ["widget"], "{file}");
    let plan = plan_payload(&mut state, json!({"scope": "plan"}));
    assert_eq!(kind_names(&plan["kind_priorities"]), ["widget"], "{plan}");
}

#[specforge_test(requirement = "FEATURE-053")]
fn plan_scope_caps_file_lists_at_50() {
    let mut state = plan_state_with_sources(60);
    let content = plan_payload(&mut state, json!({"scope": "plan"}));
    let files = content["unanalyzed_files"].as_array().unwrap();
    assert_eq!(files.len(), 50, "50 files, files only");
    assert!(
        files.iter().all(|f| f.as_str().unwrap().ends_with(".rs")),
        "a page lists only files: {files:?}"
    );
    assert_eq!(content["unanalyzed_total"], 60);
    assert_eq!(content["next_cursor"], 50);
}

#[specforge_test(requirement = "FEATURE-053")]
fn the_last_plan_page_has_no_next_cursor() {
    let mut state = plan_state_with_sources(60);
    let first = plan_payload(&mut state, json!({"scope": "plan"}));
    assert_eq!(first["scope"], "plan");
    assert_eq!(first["next_cursor"], 50);
    let last = plan_payload(&mut state, json!({"scope": "plan", "cursor": 50}));
    assert_eq!(last["scope"], "plan");
    assert!(last.get("next_cursor").is_none(), "{last}");
    assert_eq!(last["unanalyzed_files"].as_array().unwrap().len(), 10);
    assert_eq!(last["unanalyzed_total"], 60);
    for page in [&first, &last] {
        assert!(
            page["unanalyzed_files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f.as_str().unwrap().ends_with(".rs")),
            "a page lists only files: {page}"
        );
    }
}

#[test]
fn file_scope_lists_the_entities_anchored_to_the_file() {
    // `login` (src/auth.rs:3) names auth_login; `get` (src/cache.rs) names cache_get, which no spec declares.
    use specforge_project::testing::{item, naming, stored_items};
    let project = TestProject::new()
        .file("auth.spec", "behavior auth_login {\n}\n")
        .file("src/auth.rs", "\n\npub fn login() {}\n");
    stored_items(
        project.root(),
        "rust-source",
        vec![
            naming(
                item(
                    "rust:p::login",
                    "src/auth.rs",
                    3,
                    "function",
                    "public",
                    "login",
                ),
                &["auth_login"],
            ),
            naming(
                item(
                    "rust:p::get",
                    "src/cache.rs",
                    1,
                    "function",
                    "public",
                    "get",
                ),
                &["cache_get"],
            ),
        ],
    );
    let mut state = project.serve(&[
        test_extension("behavior", Some("guide text")),
        TestExtension::items(),
    ]);

    let content = prompt_payload(&infer(&mut state, json!({"scope": "file:src/auth.rs"})));
    assert_eq!(content["match_mode"], "exact");
    let refs = content["existing_entities_referencing_file"]
        .as_array()
        .unwrap();
    assert_eq!(refs.len(), 1, "{content}");
    assert_eq!(refs[0]["entity_id"], "auth_login");
    assert_eq!(refs[0]["kind"], "behavior");
    assert_eq!(refs[0]["line"], 3);
    assert_eq!(refs[0]["fact_id"], "rust:p::login");

    // A directory lists the files under it; a name no entity declares is no anchor; a substring is no match.
    let content = prompt_payload(&infer(&mut state, json!({"scope": "file:src"})));
    assert_eq!(content["match_mode"], "directory");
    assert_eq!(
        content["existing_entities_referencing_file"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    let content = prompt_payload(&infer(&mut state, json!({"scope": "file:e.rs"})));
    assert_eq!(content["match_mode"], "none");
}

/// A project on disk, compiled with `@specforge/checks`, `@gsd/core` and `@code/core`: requirement
/// `alpha` declared in `spec/main.spec`, named by the item `login` collected at `src/login.rs:1`;
/// `src/other.rs` anchors nothing.
fn anchored_project() -> (McpServer, tempfile::TempDir) {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("spec")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("specforge.json"),
        json!({"name": "probe", "version": "0.1.0", "spec_root": "spec",
               "extensions": ["@specforge/checks", "@gsd/core", "@code/core"]})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("spec/main.spec"),
        "requirement alpha \"Alpha\" {\n  text     \"first\"\n  category \"auth\"\n  tier     v2\n}\n",
    )
    .unwrap();
    std::fs::write(root.join("src/login.rs"), "pub fn login() {}\n").unwrap();
    std::fs::write(root.join("src/other.rs"), "pub fn other() {}\n").unwrap();
    let login = specforge_project::testing::item(
        "rust:probe::login",
        "src/login.rs",
        1,
        "function",
        "public",
        "login",
    );
    specforge_project::testing::stored_items(
        root,
        "rust-source",
        vec![specforge_project::testing::naming(login, &["alpha"])],
    );
    let mut server = McpServer::with_project_root(root.to_path_buf());
    server.handle_message(
        &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}).to_string(),
    );
    (server, dir)
}

/// `specforge.find_spec_for_source`'s structured result for `file_path`.
fn find_spec_for_source(server: &mut McpServer, file_path: &str) -> Value {
    tool(
        server,
        "specforge.find_spec_for_source",
        json!({"file_path": file_path}),
    )
}

fn entity_ids(entities: &Value) -> Vec<String> {
    entities
        .as_array()
        .unwrap_or_else(|| panic!("{entities}"))
        .iter()
        .map(|e| e["entity_id"].as_str().unwrap().to_string())
        .collect()
}

#[specforge_test(requirement = "FEATURE-053")]
fn infer_file_scope_agrees_with_find_spec_for_source() {
    let (mut server, _dir) = anchored_project();
    for spelling in ["src/login.rs", "./src/login.rs", "src", "login.rs"] {
        let infer = prompt_payload(&infer(
            &mut server,
            json!({"scope": format!("file:{spelling}")}),
        ));
        let tool = find_spec_for_source(&mut server, spelling);
        assert_eq!(
            infer["existing_entities_referencing_file"], tool["entities"],
            "{spelling}"
        );
        assert_eq!(infer["match_mode"], tool["match_mode"], "{spelling}");
        assert_eq!(entity_ids(&tool["entities"]), ["alpha"], "{spelling}");
    }
    // a separator on Windows, a character of a name elsewhere
    let tool = find_spec_for_source(&mut server, "src\\login.rs");
    assert_eq!(entity_ids(&tool["entities"]).is_empty(), cfg!(not(windows)));
    let tool = find_spec_for_source(&mut server, "src/login.rs");
    let alpha = &tool["entities"][0];
    assert_eq!(alpha["kind"], "requirement");
    assert_eq!(alpha["line"], 1);
    assert_eq!(alpha["fact_id"], "rust:probe::login");
}

#[specforge_test(requirement = "FEATURE-053")]
fn infer_file_scope_lists_nothing_for_an_unanchored_file() {
    let (mut server, _dir) = anchored_project();
    // main.spec declares alpha, but a spec file anchors no source.
    for file in ["src/other.rs", "main.spec", "spec/main.spec"] {
        let infer = prompt_payload(&infer(
            &mut server,
            json!({"scope": format!("file:{file}")}),
        ));
        assert_eq!(
            infer["existing_entities_referencing_file"],
            json!([]),
            "{file}"
        );
        assert_eq!(infer["match_mode"], "none", "{file}");
    }
}

/// Over a `specforge-infer.json` that cannot be used, the plan refuses with
/// E071 instead of listing every source file as unanalyzed,
/// which every `mark_analyzed` would then refuse.
#[specforge_test(requirement = "FEATURE-053")]
fn the_plan_refuses_an_unusable_manifest() {
    let mut state = TestProject::new()
        .file("src/lib.rs", "fn stub() {}\n")
        .file("specforge-infer.json", "{ nope")
        .serve(&[
            test_extension("behavior", Some("guide text")),
            TestExtension::items(),
        ]);
    let resp = infer(&mut state, json!({"scope": "plan"}));
    assert!(resp.get("result").is_none(), "{resp}");
    let data = &resp["error"]["data"];
    assert_eq!(data["code"], "schema_mismatch", "{resp}");
    assert_eq!(data["diagnostic"]["code"], "E071", "{resp}");
    assert!(
        data["message"]
            .as_str()
            .unwrap()
            .starts_with("failed to parse specforge-infer.json"),
        "{resp}"
    );
}

#[specforge_test(requirement = "FEATURE-053")]
fn infer_file_scope_with_no_project_served_is_no_project() {
    let mut server = McpServer::new();
    let init = call(&mut server, "initialize", json!({}));
    assert!(init["error"].is_null(), "{init}");
    let resp = infer(&mut server, json!({"scope": "file:src/login.rs"}));
    assert!(resp.get("result").is_none(), "{resp}");
    assert_eq!(resp["error"]["code"], -32603, "{resp}");
    assert_eq!(
        resp["error"]["data"]["code"], "precondition_failed",
        "{resp}"
    );
}
