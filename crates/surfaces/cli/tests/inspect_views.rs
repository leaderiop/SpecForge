//! Inspect on every surface (architecture plan 2026-10-06, 07).
//!
//! MCP `specforge.inspect`, the MCP context prompt and the LSP hover each
//! say what one entity is. The `*_today` tests pin what each answers on two
//! small projects, `fixtures/coverage/fx1` and `fixtures/navigation/cyc`, as
//! insta snapshots (`tests/snapshots/tests__inspect_views__*.snap`). They
//! prove no spec obligation (they pin current behavior, bugs included), so
//! they carry no `specforge_test` link; a change that alters what they pin
//! re-blesses the snapshot in the same commit, where the diff shows it.
//!
//! `hover_and_inspect_agree_on_every_entity` is the linked parity test: on
//! every entity of both projects the hover and inspect report the same
//! standing, coverage, references and diagnostics. Neither holds a testable
//! entity, an exempt one, a method or an annotation (no surviving builtin
//! declares a testable kind), so it also runs on a third project served in
//! process, `@test/checks`, and asserts each of those was compared.
//!
//! cyc holds two phases of milestone `v1.0`, Alpha (`01`) and Beta (`02`), that depend on each
//! other: a dependency cycle (gsd/E102 on each) and a reference cycle (W061, which names both).

use serde_json::{Value, json};
use specforge_extension_sdk::prelude::*;
use specforge_lsp::changes::Change;
use specforge_lsp::editor::{Editor, WorkDone};
use specforge_lsp::reaction::Reaction;
use specforge_lsp::{LspState, answers};
use specforge_mcp::testing::Served;
use specforge_project::{RuntimeSource, SharedRuntime};
use specforge_wasm::testing::InProcessRuntime;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_lsp::lsp_types::{
    Diagnostic, FileSystemWatcher, Hover, HoverContents, MessageType, Position, Url,
};

use crate::coverage_corpus::project;
use crate::parity::normalized;
use crate::support::TestProject;
use crate::support::lsp::Client;
use crate::support::pairing::{mcp_calls, served};

/// The entities of fx1 the views are pinned on: each snapshot's name, then the entity.
const FX1: [(&str, &str); 4] = [
    ("login", "login"),
    ("logout", "logout"),
    ("reset_password", "reset_password"),
    ("phase", "v1.0/01"),
];

/// The entities of cyc the views are pinned on: each snapshot's name, then the phase.
const CYC: [(&str, &str); 2] = [("alpha", "v1.0/01"), ("beta", "v1.0/02")];

/// A scratch copy of `fixtures/navigation/cyc` (its spec root is the
/// project root).
fn cyc() -> TestProject {
    TestProject::copy_of(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/navigation/cyc"),
    )
}

fn inspect(entity_id: &str) -> Value {
    json!({"name": "specforge.inspect", "arguments": {"entity_id": entity_id}})
}

/// The 0-based position of `id`'s declaration name in `text`: the line
/// whose second word is `id`'s last segment (phase `v1.0/01` is declared
/// `phase 01`), one character into the name.
fn declaration(text: &str, id: &str) -> (u32, u32) {
    let id = id.rsplit('/').next().unwrap();
    text.lines()
        .enumerate()
        .find_map(|(line, l)| {
            (l.split_whitespace().nth(1) == Some(id))
                .then(|| (line as u32, (l.find(id).unwrap() + 1) as u32))
        })
        .unwrap_or_else(|| panic!("no declaration of {id}"))
}

/// The hover markdown at each position of `file` (relative to `root`), in
/// order, from the real LSP backend serving `root`; `"null"` for no hover.
fn hovers(root: &Path, file: &str, positions: &[(u32, u32)]) -> Vec<String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut client = Client::start();
        client.open_workspace(root).await;
        let path = root.join(file);
        client.open(&path).await;
        let uri = tower_lsp::lsp_types::Url::from_file_path(&path)
            .unwrap()
            .to_string();
        let mut out = Vec::new();
        for (line, character) in positions {
            let response = client
                .request(
                    "textDocument/hover",
                    json!({"textDocument": {"uri": uri},
                           "position": {"line": line, "character": character}}),
                )
                .await;
            let result = &response["result"];
            out.push(match result["contents"]["value"].as_str() {
                Some(markdown) => markdown.to_string(),
                None => result.to_string(),
            });
        }
        out
    })
}

#[test]
fn inspect_today() {
    let mut fx1 = served(project("fx1"));
    let root_buf = fx1.root().to_path_buf();
    let root = root_buf.as_path();
    let mut calls: Vec<Value> = FX1.iter().map(|(_, id)| inspect(id)).collect();
    calls.push(inspect("ghost"));
    let results = mcp_calls(&mut fx1, &calls);
    // Positive control: requirement `login` carries its computed `proof`.
    assert_eq!(results[0]["fields"]["proof"], "not_run", "{}", results[0]);
    let names = FX1.iter().map(|(name, _)| *name).chain(["ghost"]);
    for (name, result) in names.zip(&results) {
        insta::assert_snapshot!(format!("inspect_fx1_{name}"), normalized(result, root));
    }

    let mut cyc = served(cyc());
    let root_buf = cyc.root().to_path_buf();
    let root = root_buf.as_path();
    let calls: Vec<Value> = CYC.iter().map(|(_, id)| inspect(id)).collect();
    for ((name, _), result) in CYC.iter().zip(mcp_calls(&mut cyc, &calls)) {
        insta::assert_snapshot!(format!("inspect_cyc_{name}"), normalized(&result, root));
    }
}

#[test]
fn context_prompt_today() {
    let mut fx1 = served(project("fx1"));
    let root_buf = fx1.root().to_path_buf();
    let root = root_buf.as_path();
    let calls = [json!({"method": "prompts/get", "params": {
        "name": "specforge://prompts/context", "arguments": {"entity_id": "login"}}})];
    let result = mcp_calls(&mut fx1, &calls).pop().unwrap();
    insta::assert_snapshot!("context_fx1_login", normalized(&result, root));
}

#[test]
fn hover_today() {
    let fx1 = served(project("fx1"));
    let root_buf = fx1.root().to_path_buf();
    let root = root_buf.as_path();
    let text = std::fs::read_to_string(root.join("spec/main.spec")).unwrap();
    let mut positions: Vec<(u32, u32)> = FX1.iter().map(|(_, id)| declaration(&text, id)).collect();
    // `login` inside phase `01`'s `requirements [login, logout]`.
    positions.push((7, 21));
    let markdown = hovers(root, "spec/main.spec", &positions);
    let names = FX1
        .iter()
        .map(|(name, _)| format!("hover_fx1_{name}"))
        .chain(["hover_fx1_login_reference".to_string()]);
    for (name, markdown) in names.zip(markdown) {
        insta::assert_snapshot!(name, markdown);
    }

    let cyc = cyc();
    let root = cyc.root();
    // One character into `01` of `phase 01` and `02` of `phase 02`.
    let markdown = hovers(root, "a.spec", &[(3, 7), (12, 7)]);
    for ((name, _), markdown) in CYC.iter().zip(markdown) {
        insta::assert_snapshot!(format!("hover_cyc_{name}"), markdown);
    }
}

// ── Parity ──────────────────────────────────────────────────────────────

/// The code a hover line names: the text between its first `**` pair
/// (`**W061** · …`, `- [**E003**](…) …`, `- **X900** …`).
fn code_of(line: &str) -> String {
    let start = line.find("**").unwrap() + 2;
    let end = start + line[start..].find("**").unwrap();
    line[start..end].to_string()
}

/// The ids a hover reference line lists (`- \`field\` → a, b`, `- kind via
/// \`field\`: a, b`).
fn listed_ids(line: &str) -> Vec<String> {
    let (_, ids) = line
        .split_once(" → ")
        .or_else(|| line.split_once("`: "))
        .unwrap_or_else(|| panic!("not a reference line: {line}"));
    ids.split(", ").map(str::to_string).collect()
}

/// A reference section: its count and the distinct ids it lists, sorted.
fn references(section: Option<&&str>) -> (u64, Vec<String>) {
    let Some(section) = section else {
        return (0, Vec::new());
    };
    let mut lines = section.lines();
    let heading = lines.next().unwrap();
    let count = heading
        .rsplit_once("*(")
        .and_then(|(_, n)| n.strip_suffix(")*"))
        .unwrap()
        .parse()
        .unwrap();
    let mut ids: Vec<String> = lines.flat_map(listed_ids).collect();
    ids.sort();
    ids.dedup();
    (count, ids)
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("not an array: {value}"))
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

/// Where a parity check reads the hovers: [`hovers`] from the real backend, or [`hovers_in`].
type Hovers<'a> = &'a dyn Fn(&Path, &str, &[(u32, u32)]) -> Vec<String>;

/// Every entity of the project at `root` (its spec in `file`): its hover at its declaration name
/// (from `hovers`) and `specforge.inspect` report the same facts. What was compared beyond the
/// references and diagnostics every entity has: `testable`, `exempt: <reason>`, `methods <id>`
/// and `annotated <path>`, one per entity that has it.
fn assert_hover_and_inspect_agree(served: &mut Served, file: &str, hovers: Hovers) -> Vec<String> {
    let root_buf = served.root().to_path_buf();
    let root = root_buf.as_path();
    let listed = mcp_calls(
        served,
        &[json!({"name": "specforge.list", "arguments": {}})],
    )
    .pop()
    .unwrap();
    let ids: Vec<String> = listed["entities"]
        .as_array()
        .unwrap_or_else(|| panic!("specforge.list: {listed}"))
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect();
    assert!(!ids.is_empty());
    let calls: Vec<Value> = ids.iter().map(|id| inspect(id)).collect();
    let inspected = mcp_calls(served, &calls);
    let text = std::fs::read_to_string(root.join(file)).unwrap();
    let positions: Vec<(u32, u32)> = ids.iter().map(|id| declaration(&text, id)).collect();
    let hovered = hovers(root, file, &positions);
    let mut compared = Vec::new();

    for ((id, inspect), hover) in ids.iter().zip(&inspected).zip(&hovered) {
        let sections: Vec<&str> = hover.split("\n\n---\n\n").collect();
        let header_at = sections
            .iter()
            .position(|s| {
                s.starts_with(&format!("**{}** `{id}`", inspect["kind"].as_str().unwrap()))
            })
            .unwrap_or_else(|| panic!("{id}: no entity header in\n{hover}"));
        let header = sections[header_at];
        let section = |heading: &str| sections.iter().find(|s| s.starts_with(heading));

        // The testable badge is inspect's testable.
        assert_eq!(
            header.contains("`testable`"),
            inspect["testable"] == true,
            "{id}: testable\n{hover}"
        );
        if inspect["testable"] == true {
            compared.push("testable".to_string());
        }

        // Every entity has a Coverage line: inspect's status first, then the
        // reason an exempt entity is exempt (obligated).
        let line = section("**Coverage**")
            .unwrap_or_else(|| panic!("{id}: a hover without coverage\n{hover}"));
        let status = inspect["coverage_status"].as_str().unwrap();
        let start = format!("**Coverage** · `{status}`");
        assert!(line.starts_with(&start), "{id}: {line} vs {status}");
        if status == "exempt" {
            let reason = if inspect["obligated"] == true {
                "it owes none (a union or an exempting field)"
            } else {
                "its kind need not declare obligations"
            };
            assert_eq!(*line, format!("{start} · {reason}"), "{id}");
            compared.push(format!("exempt: {reason}"));
        }

        // The references: each direction's ids, and their counts together.
        let (out_count, out_ids) = references(section("**Refers to**"));
        let (in_count, in_ids) = references(section("**Referenced by**"));
        assert_eq!(out_ids, strings(&inspect["refers_to"]), "{id}: refers to");
        assert_eq!(
            in_ids,
            strings(&inspect["referenced_by"]),
            "{id}: referenced by"
        );
        assert_eq!(
            in_count + out_count,
            (strings(&inspect["refers_to"]).len() + strings(&inspect["referenced_by"]).len())
                as u64,
            "{id}: reference counts"
        );

        // The members (ADR 0222): the Methods lines are inspect's methods, and a top-level
        // field's line ends with its annotations as inspect lists them.
        let methods = inspect["methods"].as_array().map_or(0, Vec::len);
        let listed = section("**Methods**").map_or(0, |s| s.lines().count() - 1);
        assert_eq!(listed, methods, "{id}: methods\n{hover}");
        if methods > 0 {
            compared.push(format!("methods {id}"));
        }
        for (path, annotations) in inspect["annotations"].as_object().into_iter().flatten() {
            if path.contains('.') {
                continue;
            }
            let spelled: String = annotations
                .as_array()
                .unwrap()
                .iter()
                .map(|a| match a["value"].as_str() {
                    Some(value) => format!(" @{} {value:?}", a["name"].as_str().unwrap()),
                    None => format!(" @{}", a["name"].as_str().unwrap()),
                })
                .collect();
            let line = hover
                .lines()
                .find(|l| l.starts_with(&format!("- `{path}` = ")))
                .unwrap_or_else(|| panic!("{id}: no line for `{path}`\n{hover}"));
            assert!(line.ends_with(&spelled), "{id}: {line} vs {spelled}");
            compared.push(format!("annotated {path}"));
        }

        // The diagnostics: those under the cursor and those listed, as a
        // multiset, are inspect's.
        let mut shown: Vec<String> = sections[..header_at].iter().map(|s| code_of(s)).collect();
        if let Some(listed) = section("**Diagnostics**") {
            shown.extend(listed.lines().skip(1).map(code_of));
        }
        shown.sort();
        let mut reported: Vec<String> = inspect["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["code"].as_str().unwrap().to_string())
            .collect();
        reported.sort();
        assert_eq!(shown, reported, "{id}: diagnostics\n{hover}");
    }
    compared
}

#[specforge_test_macros::test(requirement = "FEATURE-025")]
#[specforge_test_macros::test(requirement = "FEATURE-064")]
#[specforge_test_macros::test(requirement = "FEATURE-130")]
fn hover_and_inspect_agree_on_every_entity() {
    assert_hover_and_inspect_agree(&mut served(project("fx1")), "spec/main.spec", &hovers);
    assert_hover_and_inspect_agree(&mut served(cyc()), "a.spec", &hovers);

    // What no surviving builtin declares (a testable kind, an exempting field), served in process.
    let checks = checks_project();
    let runtime: SharedRuntime = checks.served().cloned().unwrap();
    let compared = assert_hover_and_inspect_agree(
        &mut Served::initialized(checks),
        "a.spec",
        &hovers_in(runtime),
    );
    for expected in [
        "testable",
        "exempt: it owes none (a union or an exempting field)",
        "exempt: its kind need not declare obligations",
        "methods alpha",
        "annotated owner",
    ] {
        assert!(
            compared.iter().any(|c| c == expected),
            "{expected}: {compared:?}"
        );
    }
}

/// The coverage view lists what stats counts as testable, and an entity's status is its standing's
/// whatever a recorded report says (ADR 0394 D5): the read views' coverage contract, on the
/// testable kind the shipped builtins lack.
#[specforge_test_macros::test(requirement = "FEATURE-064")]
#[specforge_test_macros::test(requirement = "FEATURE-130")]
fn the_coverage_rows_are_what_stats_counts_and_a_report_moves_no_status() {
    let mut served = Served::initialized(checks_project());
    let stats = served.tool("specforge.stats", json!({}));
    let rows = served.tool("specforge.coverage", json!({}))["entities"].clone();
    let ids: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["entity_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["alpha", "beta"], "{rows}");
    assert_eq!(stats["testable_count"], 2, "{stats}");

    let root = served.root().to_path_buf();
    let mut alpha_status = |recorded: Option<&str>| {
        if let Some(status) = recorded {
            let tests = json!([{"name": "alpha_test", "status": status, "verify": "alpha runs"}]);
            let report = json!({"runner": "fixture", "results": {"alpha": {"tests": tests}}});
            std::fs::write(root.join("specforge-report.json"), report.to_string()).unwrap();
        }
        let rows = served.tool("specforge.coverage", json!({"entity_id": "alpha"}));
        rows["entities"][0]["status"].as_str().unwrap().to_string()
    };
    for recorded in [None, Some("failed"), Some("passed")] {
        assert_eq!(alpha_status(recorded), "uncovered", "{recorded:?}");
    }
}

// ── A testable kind, in process ─────────────────────────────────────────

const CHECKS: &str = "@test/checks";

/// `@test/checks`: `check` is testable (verify kind `unit`) and owes obligations (W909 on no
/// `verify`) unless its `abstract` is set; `note` is testable and owes none.
fn checks() -> InProcessRuntime {
    InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new(CHECKS, "1.0.0"));
        c.kind("check", |k| {
            k.keyword("check")
                .testable(true)
                .supports_verify(true)
                .verify_kinds(&["unit"]);
            k.field("owner", |f| {
                f.field_type(FieldType::String);
            });
            k.field("abstract", |f| {
                f.field_type(FieldType::Bool).exempts_obligations();
            });
        });
        c.kind("note", |k| {
            k.keyword("note").testable(true).supports_verify(true);
        });
        c.rule("W909", |r| {
            r.check(CheckKind::NoVerifyStatements)
                .target_kind("check")
                .field("verify")
                .severity(ValidationSeverity::Warning)
                .message_template("{kind} '{id}' declares no verify obligations");
        });
        c.code("W909", |d| {
            d.title("No verify obligations")
                .explanation("A check declares none.");
        });
        c
    })
}

/// a.spec on `@test/checks`: `alpha` declares an obligation, a method and an annotated field;
/// `beta` owes obligations and declares none (W909); `gamma` is abstract (exempt, obligated);
/// `delta` is a note (exempt, not obligated).
fn checks_project() -> TestProject {
    TestProject::new()
        .enabling(&[CHECKS])
        .serving(checks())
        .file(
            "a.spec",
            concat!(
                "check alpha \"Alpha\" {\n  owner \"ops\" @reviewed \"yes\"\n",
                "  method run(x: Int) -> Bool\n  verify unit \"alpha runs\"\n}\n\n",
                "check beta \"Beta\" {\n}\n\n",
                "check gamma \"Gamma\" {\n  abstract true\n}\n\n",
                "note delta \"Delta\" {\n}\n",
            ),
        )
}

/// [`hovers`] from the LSP's own reaction and answers, the project's extensions run by `runtime`:
/// the backend serves only the project's component runtime.
fn hovers_in(runtime: SharedRuntime) -> impl Fn(&Path, &str, &[(u32, u32)]) -> Vec<String> {
    move |root, file, positions| {
        let state = Arc::new(RwLock::new(LspState::new()));
        let source = RuntimeSource::Fixed(Some(Arc::clone(&runtime)));
        let mut reaction = Reaction::new(Silent, Arc::clone(&state), source);
        reaction.open(Some(root.to_path_buf()));
        let path = root.join(file);
        let uri = Url::from_file_path(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        state.blocking_write().open_document(&uri, &text, 1);
        reaction.react(Change::Edited(vec![uri.clone()]));
        let state = state.blocking_read();
        positions
            .iter()
            .map(|&(line, character)| {
                match answers::hover(&state, &uri, Position { line, character }) {
                    Some(Hover {
                        contents: HoverContents::Markup(markup),
                        ..
                    }) => markup.value,
                    other => format!("{other:?}"),
                }
            })
            .collect()
    }
}

/// An editor that shows nothing: the hover is all this harness reads.
struct Silent;

impl Editor for Silent {
    fn publish(&mut self, _: Url, _: Vec<Diagnostic>, _: Option<i32>) {}
    fn watch(&mut self, _: &[FileSystemWatcher]) -> Result<(), String> {
        Ok(())
    }
    fn log(&mut self, _: MessageType, _: String) {}
    fn progress(&mut self, _: WorkDone) {}
    fn refresh_tokens(&mut self) {}
    fn refresh_lenses(&mut self) {}
    fn graph_changed(&mut self) {}
}
