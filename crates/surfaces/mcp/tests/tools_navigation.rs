use crate::support::*;
use serde_json::{Value, json};
use specforge_extension_sdk::prelude::{PassDiagnostic, PassSpan};
use specforge_mcp::McpServer;
use specforge_test::prelude::*;

/// test.spec: `alpha` on lines 1–4, `beta` on lines 10–12 (its
/// `problem` on line 11).
const TEST_SPEC: &str = concat!(
    "behavior alpha \"Alpha Behavior\" {\n",
    "    contract \"The system MUST do alpha\"\n    features [beta]\n",
    "    verify unit \"test alpha\"\n",
    "}\n",
    "\n\n\n\n",
    "feature beta \"Beta Feature\" {\n",
    "    problem \"Users need it\"\n",
    "}\n",
);

/// The project every in-process test serves, before its own files.
fn project() -> TestProject {
    TestProject::new().file("test.spec", TEST_SPEC)
}

fn test_server() -> Served {
    project().serve(&[TestExtension::software()])
}

/// `text` after `line - 1` line breaks: placed after what precedes it, an
/// entity it declares starts `line - 1` lines below the line it follows
/// (on line `line` of a file it begins).
fn at_line(line: usize, text: &str) -> String {
    format!("{}{text}", "\n".repeat(line - 1))
}

/// The outline of `file`, as entity ids in the order returned.
fn outline_ids(server: &mut McpServer, file: &str) -> Vec<String> {
    let resp = call_tool(server, "specforge.outline", json!({"file": file}));
    let parsed: Value =
        serde_json::from_str::<Value>(&tool_text(&resp)).unwrap()["entries"].clone();
    parsed
        .as_array()
        .unwrap_or_else(|| panic!("no outline in {resp}"))
        .iter()
        .map(|e| e["entity_id"].as_str().unwrap().to_string())
        .collect()
}

/// A server whose order.spec declares `early` (line 5), `middle` (line 12)
/// and `late` (line 20): the graph holds them by id (early, late, middle),
/// not in line order.
fn server_with_unordered_file() -> Served {
    project()
        .file(
            "order.spec",
            format!(
                "{}{}{}",
                at_line(5, "behavior early \"Early\" {\n}\n"),
                at_line(6, "behavior middle \"Middle\" {\n}\n"),
                at_line(7, "behavior late \"Late\" {\n}\n"),
            ),
        )
        .serve(&[TestExtension::software()])
}

/// A server serving a project of `files` with `@gsd/core` and its required
/// peer, compiled from disk: spans come from the parser.
fn served(files: &[(&str, &str)]) -> Served {
    files
        .iter()
        .fold(
            TestProject::new().enabling(&["@specforge/checks", "@gsd/core"]),
            |project, (file, text)| project.file(file, text),
        )
        .serve_components()
}

/// Requirement `SESSION-01`, its name on line 1 from column 13.
const LIMIT: &str =
    "requirement SESSION-01 \"Limit\" {\n  text \"x\"\n  category \"Auth\"\n  tier v2\n}\n";
/// Phase `v1.0/01` lists `SESSION-01` (line 2, column 17) in milestone `v1.0` (line 3, column 13); it has no
/// `success_criteria`, so it carries E006.
const LOGIN: &str = "phase 01 \"Login\" {\n  requirements [SESSION-01]\n  milestone v1.0\n  slug \"login\"\n  \
                     goal \"Users log in\"\n}\n\nmilestone v1.0 \"One\" {\n}\n";

/// The result of `tool` with `args`, parsed.
fn result(server: &mut McpServer, tool: &str, args: Value) -> Value {
    let resp = call_tool(server, tool, args);
    let parsed: Value =
        serde_json::from_str(&tool_text(&resp)).unwrap_or_else(|e| panic!("{e}: {resp}"));
    // The array tools answer an object holding the array.
    let key = match tool {
        "specforge.outline" => "entries",
        "specforge.suggest_fixes" => "fixes",
        _ => return parsed,
    };
    parsed.get(key).cloned().unwrap_or(parsed)
}

// --- specforge.inspect ---

/// The statement inspect reports is the field the extension declares
/// headline and normative, not whatever field is named `contract`.
#[test]
fn inspect_reports_no_contract_its_kind_does_not_declare() {
    let mut server = test_server();
    let resp = call_tool(
        &mut server,
        "specforge.inspect",
        json!({"entity_id": "alpha"}),
    );
    let parsed: Value = serde_json::from_str(&tool_text(&resp)).unwrap();
    assert!(parsed["contract"].is_null(), "{parsed}");
    assert!(parsed["fields"]["contract"].is_string(), "{parsed}");
}

// B:provide_mcp_inspect_tool — verify unit "returns entity details"
#[specforge_test(requirement = "FEATURE-069")]
fn inspect_returns_details() {
    let mut server = project().serve(&[TestExtension::software().headline("behavior")]);
    let resp = call_tool(
        &mut server,
        "specforge.inspect",
        json!({"entity_id": "alpha"}),
    );
    let text = tool_text(&resp);
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["entity_id"], "alpha");
    assert_eq!(parsed["kind"], "behavior");
    assert!(parsed["source_span"].is_object());
    assert!(parsed["contract"].is_string());
    assert!(parsed["verify_declarations"].is_array());
}

// B:provide_mcp_inspect_tool — verify unit "includes reference count"
#[specforge_test(requirement = "FEATURE-069")]
fn inspect_includes_referenced_by_and_refers_to() {
    let mut server = test_server();
    let parsed = result(
        &mut server,
        "specforge.inspect",
        json!({"entity_id": "alpha"}),
    );
    // alpha -> beta is alpha's only edge: alpha refers to beta, and nothing
    // references alpha.
    assert_eq!(parsed["referenced_by"], json!([]));
    assert_eq!(parsed["refers_to"], json!(["beta"]));
    assert_eq!(parsed["verify_declarations"], json!([unit("test alpha")]));
    // The deprecated aliases are gone.
    assert!(parsed.get("references").is_none(), "{parsed}");
    assert!(parsed.get("reference_count").is_none(), "{parsed}");

    let parsed = result(
        &mut server,
        "specforge.inspect",
        json!({"entity_id": "beta"}),
    );
    assert_eq!(parsed["referenced_by"], json!(["alpha"]));
    assert_eq!(parsed["refers_to"], json!([]));
}

// B:provide_mcp_inspect_tool — verify unit "unknown entity returns error"
#[specforge_test(requirement = "FEATURE-069")]
fn inspect_unknown_entity() {
    let mut server = test_server();
    let resp = call_tool(
        &mut server,
        "specforge.inspect",
        json!({"entity_id": "nonexistent"}),
    );
    // C9-00/C9-12: entity-not-found is a tool execution error — the tool ran
    // and the domain state did not match — so it surfaces as an isError
    // result, not a -32602 protocol error.
    assert!(
        resp["result"]["isError"] == true,
        "domain failure must be an isError tool result"
    );
}

#[specforge_test(requirement = "FEATURE-069")]
fn inspect_returns_every_field() {
    let mut server = project()
        .file(
            "ids.spec",
            "invariant unique_ids \"Unique ids\" {\n    guarantee \"Ids MUST be unique\"\n    risk medium\n}\n",
        )
        .serve(&[TestExtension::software().string_field("invariant", "risk")]);
    let resp = call_tool(
        &mut server,
        "specforge.inspect",
        json!({"entity_id": "unique_ids"}),
    );
    let parsed: Value = serde_json::from_str(&tool_text(&resp)).unwrap();
    assert_eq!(parsed["fields"]["guarantee"], "Ids MUST be unique");
    assert_eq!(parsed["fields"]["risk"], "medium");
    assert!(parsed["contract"].is_null(), "an invariant has no contract");
}

#[specforge_test(requirement = "FEATURE-069")]
fn inspect_coverage_matches_the_coverage_tool() {
    let mut server = test_server();
    let statuses = |server: &mut McpServer| {
        let resp = call_tool(server, "specforge.inspect", json!({"entity_id": "alpha"}));
        let inspect: Value = serde_json::from_str(&tool_text(&resp)).unwrap();
        let resp = call_tool(server, "specforge.coverage", json!({"entity_id": "alpha"}));
        let coverage: Value =
            serde_json::from_str::<Value>(&tool_text(&resp)).unwrap()["entities"].clone();
        (
            inspect["coverage_status"].as_str().unwrap().to_string(),
            coverage[0]["status"].as_str().unwrap().to_string(),
        )
    };
    // The recorded report is a check input: written to disk, it is read
    // by the next call (ADR 0014 D8).
    let report = |server: &Served, tests: &str| {
        server.write(
            "specforge-report.json",
            &format!(r#"{{"results":{{"alpha":{{"tests":[{tests}]}}}}}}"#),
        );
    };

    // A passing test that names no obligation proves none of them.
    report(&server, r#"{"name":"t","status":"passed"}"#);
    let (inspect, coverage) = statuses(&mut server);
    assert_eq!(inspect, "uncovered");
    assert_eq!(inspect, coverage);

    report(
        &server,
        r#"{"name":"t","status":"passed","verify":"test alpha"}"#,
    );
    let (inspect, coverage) = statuses(&mut server);
    // A test naming the obligation proves nothing on the host (ADR 0394 D5).
    assert_eq!(inspect, "uncovered");
    assert_eq!(inspect, coverage);
}

#[specforge_test(requirement = "FEATURE-069")]
fn inspect_diagnostics_are_the_entitys_own() {
    // tasks.spec: `task` on lines 20–22, `task_id_uniqueness` on 30–34.
    let tasks = format!(
        "{}{}",
        at_line(
            20,
            "invariant task \"Task\" {\n    guarantee \"a task exists\"\n}\n"
        ),
        at_line(
            8,
            "invariant task_id_uniqueness \"Unique\" {\n    guarantee \"ids are unique\"\n    // one\n    // two\n}\n"
        ),
    );
    let at = |start_line, end_line| PassSpan {
        file: "tasks.spec".into(),
        start_line,
        start_col: 1,
        end_line,
        end_col: 2,
    };
    // Two findings placed by their spans (task_id_uniqueness's block, a
    // line inside task's), two by the entity they name.
    let mut server = project()
        .file("tasks.spec", &tasks)
        .serve(&[TestExtension::software()
            .reporting(PassDiagnostic::warning("W099", "a finding").with_span(at(30, 34)))
            .reporting(PassDiagnostic::warning("W100", "a finding").with_span(at(21, 21)))
            .reporting(PassDiagnostic::warning("W101", "a finding").with_entity("task"))
            .reporting(
                PassDiagnostic::warning("W102", "a finding").with_entity("task_id_uniqueness"),
            )]);
    let codes = |server: &mut McpServer, id: &str| {
        let resp = call_tool(server, "specforge.inspect", json!({"entity_id": id}));
        let parsed: Value = serde_json::from_str(&tool_text(&resp)).unwrap();
        parsed["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["code"].as_str().unwrap().replace("test.ext/", ""))
            .collect::<Vec<_>>()
    };
    assert_eq!(codes(&mut server, "task"), vec!["W100", "W101"]);
    assert_eq!(
        codes(&mut server, "task_id_uniqueness"),
        vec!["W099", "W102"]
    );
}

#[specforge_test(requirement = "FEATURE-069")]
fn inspect_attributes_spanless_diagnostics_by_data() {
    // A reference cycle: no span, its entities in its data.
    // and a spanless diagnostic whose message quotes `gamma` but whose
    // data names nothing, a check-phase pass's.
    let mut server = TestProject::new()
        .file(
            "a.spec",
            "behavior alpha \"A\" {\n  depends_on [beta]\n}\nbehavior beta \"B\" {\n  depends_on [alpha]\n}\nbehavior gamma \"G\" {\n}\n",
        )
        .serve(&[TestExtension::software()
            .reference("behavior", "depends_on", "behavior")
            .reporting(PassDiagnostic::warning(
                "W900",
                "behavior 'gamma' is mentioned here",
            ))]);
    let codes = |server: &mut McpServer, id: &str| -> Vec<String> {
        let parsed = result(server, "specforge.inspect", json!({"entity_id": id}));
        parsed["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["code"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(codes(&mut server, "alpha").contains(&"W061".to_string()));
    assert!(codes(&mut server, "beta").contains(&"W061".to_string()));
    assert!(!codes(&mut server, "gamma").contains(&"W061".to_string()));

    // A spanless diagnostic whose message quotes an ID but whose data
    // names none belongs to nobody.
    let w900 = server
        .state()
        .diagnostics()
        .into_iter()
        .find(|d| d.code == "test.ext/W900")
        .expect("the pass reports W900");
    assert!(w900.span.is_none() && w900.data.is_none(), "{w900:?}");
    assert!(!codes(&mut server, "gamma").contains(&"test.ext/W900".to_string()));
}

// --- specforge.find_definition ---

// B:provide_mcp_find_definition_tool — verify unit "returns source location"
#[specforge_test(requirement = "FEATURE-069")]
fn find_definition_returns_location() {
    let mut server = served(&[("limit.spec", LIMIT), ("login.spec", LOGIN)]);
    let parsed = result(
        &mut server,
        "specforge.find_definition",
        json!({"entity_id": "SESSION-01"}),
    );
    // The position is the entity's name, where a cursor goes.
    assert_eq!(parsed["entity_id"], "SESSION-01");
    assert_eq!(parsed["file_path"], "limit.spec");
    assert_eq!(
        (&parsed["line"], &parsed["column"]),
        (&json!(1), &json!(13))
    );
    assert_eq!(
        parsed["name_span"],
        json!({"file": "limit.spec", "start_line": 1, "start_col": 13, "end_line": 1, "end_col": 23})
    );
    assert_eq!(
        parsed["source_span"],
        json!({"file": "limit.spec", "start_line": 1, "start_col": 1, "end_line": 5, "end_col": 2})
    );
    assert_eq!(parsed["precision"], "token");

    // An indented declaration: nested.spec line 7 is
    // `    behavior indented "Indented" {`, its name at column 14.
    let mut server = project()
        .file(
            "nested.spec",
            at_line(7, "    behavior indented \"Indented\" {\n    }\n"),
        )
        .serve(&[TestExtension::software()]);
    let parsed = result(
        &mut server,
        "specforge.find_definition",
        json!({"entity_id": "indented"}),
    );
    assert_eq!(
        (&parsed["file_path"], &parsed["line"], &parsed["column"]),
        (&json!("nested.spec"), &json!(7), &json!(14))
    );
    // The block starts at the keyword, column 5.
    assert_eq!(parsed["source_span"]["start_col"], 5, "{parsed}");
    assert_eq!(parsed["precision"], "token");
}

// B:provide_mcp_find_definition_tool — verify unit "unknown entity returns error"
#[specforge_test(requirement = "FEATURE-069")]
fn find_definition_unknown_entity() {
    let mut server = test_server();
    let resp = call_tool(
        &mut server,
        "specforge.find_definition",
        json!({"entity_id": "nonexistent"}),
    );
    // C9-00/C9-12: entity-not-found is a tool execution error — the tool ran
    // and the domain state did not match — so it surfaces as an isError
    // result, not a -32602 protocol error.
    assert!(
        resp["result"]["isError"] == true,
        "domain failure must be an isError tool result"
    );
}

// --- specforge.find_references ---

// B:provide_mcp_find_references_tool — verify unit "returns referencing entities"
#[specforge_test(requirement = "FEATURE-069")]
fn find_references_returns_refs() {
    let mut server = served(&[("limit.spec", LIMIT), ("login.spec", LOGIN)]);
    let parsed = result(
        &mut server,
        "specforge.find_references",
        json!({"entity_id": "SESSION-01"}),
    );
    assert_eq!(parsed["entity_id"], "SESSION-01");
    // One location per occurrence: the token as written, its field.
    assert_eq!(
        parsed["locations"],
        json!([{
            "referencing_entity_id": "v1.0/01",
            "referenced_entity_id": "SESSION-01",
            "field": "requirements",
            "role": "reference",
            "precision": "token",
            "source_span": {"file": "login.spec", "start_line": 2, "start_col": 17, "end_line": 2, "end_col": 27}
        }])
    );
}

#[specforge_test(requirement = "FEATURE-069")]
fn find_references_direction_and_declaration() {
    let mut server = served(&[("limit.spec", LIMIT), ("login.spec", LOGIN)]);
    let mut spans = |args: Value| -> Vec<String> {
        let parsed = result(&mut server, "specforge.find_references", args);
        parsed["locations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                let s = &l["source_span"];
                format!(
                    "{} {}:{} {} {}",
                    s["file"].as_str().unwrap(),
                    s["start_line"],
                    s["start_col"],
                    l["role"].as_str().unwrap(),
                    l["referencing_entity_id"].as_str().unwrap()
                )
            })
            .collect()
    };
    assert_eq!(
        spans(json!({"entity_id": "SESSION-01", "include_declaration": true})),
        [
            "limit.spec 1:13 declaration SESSION-01",
            "login.spec 2:17 reference v1.0/01"
        ]
    );
    // Incoming is the default: nothing references the phase.
    assert!(spans(json!({"entity_id": "v1.0/01"})).is_empty());
    assert_eq!(
        spans(json!({"entity_id": "v1.0/01", "direction": "outgoing"})),
        [
            "login.spec 2:17 reference v1.0/01",
            "login.spec 3:13 reference v1.0/01"
        ]
    );
    assert_eq!(
        spans(json!({"entity_id": "v1.0/01", "direction": "both", "include_declaration": true})),
        [
            "login.spec 1:7 declaration v1.0/01",
            "login.spec 2:17 reference v1.0/01",
            "login.spec 3:13 reference v1.0/01"
        ]
    );
    let resp = call_tool(
        &mut server,
        "specforge.find_references",
        json!({"entity_id": "v1.0/01", "direction": "sideways"}),
    );
    assert_eq!(resp["result"]["isError"], true, "{resp}");
    assert!(tool_text(&resp).contains("direction"), "{resp}");
}

// B:provide_mcp_find_references_tool — verify unit "unknown entity returns error"
#[specforge_test(requirement = "FEATURE-069")]
fn find_references_unknown_entity() {
    let mut server = test_server();
    let resp = call_tool(
        &mut server,
        "specforge.find_references",
        json!({"entity_id": "nonexistent"}),
    );
    // C9-00/C9-12: entity-not-found is a tool execution error — the tool ran
    // and the domain state did not match — so it surfaces as an isError
    // result, not a -32602 protocol error.
    assert!(
        resp["result"]["isError"] == true,
        "domain failure must be an isError tool result"
    );
}

// --- specforge.outline ---

// B:provide_mcp_outline_tool — verify unit "returns entities in file"
#[specforge_test(requirement = "FEATURE-069")]
fn outline_returns_entities_in_file() {
    let mut server = test_server();
    let resp = call_tool(
        &mut server,
        "specforge.outline",
        json!({"file": "test.spec"}),
    );
    let text = tool_text(&resp);
    let parsed: Value = serde_json::from_str::<Value>(&text).unwrap()["entries"].clone();
    let entries = parsed.as_array().unwrap();
    for entry in entries {
        assert_eq!(entry["range"]["file"], "test.spec");
    }
    // Both of test.spec's entities, and none from another file.
    server.write(
        "other.spec",
        &at_line(3, "behavior elsewhere \"Elsewhere\" {\n}\n"),
    );
    assert_eq!(outline_ids(&mut server, "test.spec"), vec!["alpha", "beta"]);
    assert_eq!(outline_ids(&mut server, "other.spec"), vec!["elsewhere"]);
}

#[specforge_test(requirement = "FEATURE-069")]
fn outline_of_a_missing_file_is_an_error() {
    let mut server = test_server();
    let resp = call_tool(
        &mut server,
        "specforge.outline",
        json!({"file": "nonexistent.spec"}),
    );
    let error = crate::tool_errors::mcp_error(&resp);
    assert_eq!(error["code"], "file_not_found", "{error}");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.contains("nonexistent.spec"), "{resp}");
}

#[test]
fn outline_of_an_existing_file_without_entities_is_empty() {
    let mut server = project()
        .file("empty.spec", "// nothing yet\n")
        .serve(&[TestExtension::software()]);

    let resp = call_tool(
        &mut server,
        "specforge.outline",
        json!({"file": "empty.spec"}),
    );
    let parsed: Value =
        serde_json::from_str::<Value>(&tool_text(&resp)).unwrap()["entries"].clone();
    assert_eq!(parsed, json!([]));
}

// B:provide_mcp_outline_tool — verify unit "sorted by line number"
#[specforge_test(requirement = "FEATURE-069")]
fn outline_sorted_by_line() {
    let mut server = server_with_unordered_file();
    assert_eq!(
        outline_ids(&mut server, "order.spec"),
        vec!["early", "middle", "late"]
    );
}

// --- specforge.suggest_fixes ---

/// [`LOGIN`]; the logout phase `v1.0/02` (lines 11-16), which lists `SESION-01` (line 12, column 17), which no
/// entity declares and is close to `SESSION-01`; and phase `03` (lines 18-22) of milestone `v9.9`, which no entity
/// declares and is close to no id, but a milestone can be stubbed.
const NAV_LOGIN: &str = "phase 01 \"Login\" {\n  requirements [SESSION-01]\n  milestone v1.0\n  slug \"login\"\n  \
                         goal \"Users log in\"\n}\n\nmilestone v1.0 \"One\" {\n}\n\n\
                         phase 02 \"Logout\" {\n  requirements [SESION-01]\n  milestone v1.0\n  slug \"logout\"\n  \
                         goal \"Users log out\"\n}\n\n\
                         phase 03 \"Later\" {\n  milestone v9.9\n  slug \"later\"\n  goal \"Later\"\n}\n";

/// The fixes `args` asks for, as `"title kind code | file L:C-L:C new_text…"`.
fn fixes(server: &mut McpServer, args: Value) -> Vec<String> {
    let parsed = result(server, "specforge.suggest_fixes", args);
    parsed
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let edits: Vec<String> = f["edits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    let r = &e["range"];
                    format!(
                        "{} {}:{}-{}:{} {:?}",
                        e["file_path"].as_str().unwrap(),
                        r["start_line"],
                        r["start_col"],
                        r["end_line"],
                        r["end_col"],
                        e["new_text"].as_str().unwrap()
                    )
                })
                .collect();
            format!(
                "{} {} {} | {}",
                f["title"].as_str().unwrap(),
                f["kind"].as_str().unwrap(),
                f["diagnostic_code"].as_str().unwrap_or("-"),
                edits.join(" | ")
            )
        })
        .collect()
}

const REPLACE: &str =
    "Replace with 'SESSION-01' quickfix E003 | login.spec 12:17-12:26 \"SESSION-01\"";

/// The stub of the missing milestone `v9.9`, written after milestone `v1.0` (at line 11, before phase `02`).
const CREATE: &str = "Create milestone stub for v9.9 refactor E003 | login.spec 11:1-11:1 \"milestone v9.9 \\\"v9.9\\\" {\\n}\\n\\n\"";

// B:provide_mcp_suggest_fixes_tool — verify unit "returns suggestions from diagnostics"
#[specforge_test(requirement = "FEATURE-069")]
fn suggest_fixes_returns_suggestions() {
    let mut server = served(&[("limit.spec", LIMIT), ("login.spec", NAV_LOGIN)]);
    // Each fix carries the edits that apply it.
    assert_eq!(
        fixes(&mut server, json!({"entity_id": "v1.0/02"})),
        [REPLACE]
    );
    assert_eq!(
        fixes(&mut server, json!({"entity_id": "v9.9/03"})),
        [CREATE]
    );
}

#[specforge_test(requirement = "FEATURE-069")]
fn suggest_fixes_for_a_clean_entity_is_empty() {
    let mut server = served(&[("limit.spec", LIMIT), ("login.spec", NAV_LOGIN)]);
    let inspected = result(
        &mut server,
        "specforge.inspect",
        json!({"entity_id": "SESSION-01"}),
    );
    assert_eq!(inspected["diagnostics"], json!([]), "{inspected}");
    assert!(fixes(&mut server, json!({"entity_id": "SESSION-01"})).is_empty());
    // A diagnostic whose data names no fix offers none: the login phase's E006 (no `success_criteria`) has
    // suggestion text, not edits.
    let login = result(
        &mut server,
        "specforge.inspect",
        json!({"entity_id": "v1.0/01"}),
    );
    assert!(
        login["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E006"),
        "{login}"
    );
    assert!(fixes(&mut server, json!({"entity_id": "v1.0/01"})).is_empty());
}

#[specforge_test(requirement = "FEATURE-069")]
fn suggest_fixes_diagnostic_code_filter() {
    let mut server = served(&[("limit.spec", LIMIT), ("login.spec", NAV_LOGIN)]);
    assert_eq!(
        fixes(&mut server, json!({"diagnostic_code": "E003"})),
        [REPLACE, CREATE]
    );
    assert!(fixes(&mut server, json!({"diagnostic_code": "E006"})).is_empty());
}

#[test]
fn suggest_fixes_entity_and_file_filters() {
    let mut server = served(&[("limit.spec", LIMIT), ("login.spec", NAV_LOGIN)]);
    assert_eq!(
        fixes(&mut server, json!({"file_path": "login.spec"})),
        [REPLACE, CREATE]
    );
    assert!(fixes(&mut server, json!({"file_path": "limit.spec"})).is_empty());
    assert!(fixes(&mut server, json!({"entity_id": "v1.0/01"})).is_empty());
    let resp = call_tool(
        &mut server,
        "specforge.suggest_fixes",
        json!({"entity_id": "nope"}),
    );
    assert_eq!(resp["result"]["isError"], true, "{resp}");
}

#[specforge_test(requirement = "FEATURE-069")]
fn outline_nests_an_entitys_methods() {
    // store.spec: the port `store`, its method `load` on line 3.
    let mut server = project()
        .file(
            "store.spec",
            "port store \"Store\" {\n    // what it stores\n    method load(path: Path) -> Store\n\n}\n",
        )
        .serve(&[TestExtension::software().kind("port", false)]);

    let resp = call_tool(
        &mut server,
        "specforge.outline",
        json!({"file": "store.spec"}),
    );
    let parsed: Value =
        serde_json::from_str::<Value>(&tool_text(&resp)).unwrap()["entries"].clone();

    let children = parsed[0]["children"].as_array().unwrap();
    assert_eq!(children.len(), 1, "{parsed}");
    assert_eq!(children[0]["entity_id"], "store.load");
    assert_eq!(children[0]["kind"], "method");
    assert_eq!(children[0]["title"], "load(path: Path) -> Store");
    assert_eq!(children[0]["range"]["start_line"], 3);
    // An entity without members has no children key.
    let flat = call_tool(
        &mut server,
        "specforge.outline",
        json!({"file": "test.spec"}),
    );
    let flat = &tool_json(&flat)["entries"][0];
    assert_eq!(flat["entity_id"], "alpha", "{flat}");
    assert!(flat.get("children").is_none(), "{flat}");
}
