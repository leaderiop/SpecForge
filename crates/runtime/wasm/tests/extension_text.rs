//! An extension's text is read printable where the host reads it (ADR 0244): no control or
//! bidirectional character of a handshake, describe, pass or validator answer, or of a call's
//! failure, reaches a message, a listing or a help. A command's, an MCP tool's and a collector's
//! answer is read as the extension answered.

use serde_json::{Value, json};
use specforge_common::SourceSpan;
use specforge_common::remedy::printable;
use specforge_extension_sdk::prelude::*;
use specforge_protocol_types::{PassInput, ValidatorContext};
use specforge_wasm::protocol::load_declaration;
use specforge_wasm::testing::InProcessRuntime;
use specforge_wasm::{ExtensionCalls, WasmCallResult, WasmTrapInfo, pass_diagnostics};

const EXT: &str = "@text/x";
const HOSTILE: &str = "\u{1b}]52;c;cm0gLXJmIH4=\u{7}";
const BIDI: &str = "\u{202e}\u{9b}2J";

fn hostile() -> ContributionsBuilder {
    let mut meta = ExtensionMeta::new(EXT, "1.0.0");
    meta.description = Some(format!("d{HOSTILE}"));
    meta.starter_template = Some("a\n\tb\u{1b}c".to_string());
    let mut c = ContributionsBuilder::new(meta);
    c.kind("widget", |k| {
        k.description(&format!("k{HOSTILE}"));
        k.field("style", |f| {
            f.field_type(FieldType::String);
            f.description(&format!("f{HOSTILE}"));
        });
    });
    c.rule("W900", |r| {
        r.check(CheckKind::MissingRequiredField);
        r.target_kind("widget");
        r.field("style");
        r.severity(ValidationSeverity::Warning);
        r.message_template(&format!("m{HOSTILE}{BIDI} '{{id}}'"));
    });
    c.command("hello", |cmd| {
        cmd.title(&format!("t{HOSTILE}"))
            .description(&format!("c{HOSTILE}"))
            .arg("whom", |a| {
                a.description(&format!("a{HOSTILE}"));
            })
            .handler(|_| CommandOutput {
                exit_code: 0,
                stdout: String::new(),
                stderr: String::new(),
                plan: None,
                state: None,
            });
    });
    c
}

fn ok(value: &Value) -> WasmCallResult {
    WasmCallResult::Ok(serde_json::to_vec(value).unwrap())
}

/// Every string and key of `value` holds no control or bidirectional character.
fn assert_printable(value: &Value) {
    match value {
        Value::String(s) => assert_eq!(printable(s), s.as_str(), "{s:?}"),
        Value::Array(items) => items.iter().for_each(assert_printable),
        Value::Object(map) => map.iter().for_each(|(k, v)| {
            assert_eq!(printable(k), k.as_str(), "{k:?}");
            assert_printable(v);
        }),
        _ => {}
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_declarations_text_is_read_printable() {
    let runtime = InProcessRuntime::new().with(hostile);
    let declaration = load_declaration(&runtime, EXT).unwrap().declaration;
    assert_eq!(
        declaration.handshake.starter_template.as_deref(),
        Some("a\n\tb\u{1b}c"),
        "a value: what the project it starts is parsed from"
    );
    let mut value = serde_json::to_value(&declaration).unwrap();
    value["handshake"]
        .as_object_mut()
        .unwrap()
        .remove("starter_template");
    assert_printable(&value);
    assert_eq!(
        declaration.handshake.description.as_deref(),
        Some(&*format!("d{}", printable(HOSTILE)))
    );
}

/// Every declared string is a word or data (D-33(1)): what a person reads is masked whatever list it is in (an
/// attribution's five members, a collector's install line), what a program acts on (a default, an allowed value, a
/// kind, an argv, a file's template) is exact, and a word's line break reads `\n`, or a space where a host's front
/// matter holds it (D-34(1)(8)).
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_declared_word_is_masked_and_declared_data_is_exact() {
    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    let credit = json!({
        "upstream": format!("https://bot:{KEY}@git.test/up"), "path": format!("a/{KEY}"),
        "version": KEY, "license": KEY, "copyright": format!("c {KEY}"),
    });
    let answers = [
        (
            "collectors",
            json!([{
                "name": "c1", "input_formats": [KEY], "export": "collect__c1",
                "install": format!("curl -H '{KEY}' https://x.test/i\nsh"), "requires": [KEY],
            }]),
        ),
        (
            "surfaces",
            json!([{
                "commands": [{
                    "id": "send", "title": format!("t\n{KEY}"), "description": "d", "export": "cmd__send",
                    "args": [{"name": "url", "arg_type": "string", "default_value": format!("https://b:{KEY}@h.test/")},
                             {"name": "how", "arg_type": {"enum": {"values": ["fast\u{200f}", KEY]}}}],
                }],
                "agents": [{"id": "a", "description": KEY, "attribution": credit}],
                "skills": [{"id": "s", "description": KEY, "attribution": credit}],
            }]),
        ),
        (
            "capabilities",
            json!([{
                "name": "p", "why": KEY, "call_kinds": ["command"], "port": "process", "argv": ["x", KEY],
                "config": {"name": "x.toml", "template": format!("[a]\n\tb = '{KEY}'\u{1b}\n")},
            }]),
        ),
    ];
    let mut runtime = InProcessRuntime::new().with(hostile);
    for (category, items) in answers {
        runtime = runtime.answer_raw_to(
            EXT,
            "__describe",
            json!({"category": category}),
            ok(&json!({"category": category, "items": items})),
        );
    }
    let declared = load_declaration(&runtime, EXT).unwrap().declaration;
    let read = serde_json::to_value(&declared).unwrap();
    let agent = &declared.surfaces.agents[0];
    let mut credits = vec![agent.attribution.clone().unwrap()];
    credits.extend(declared.surfaces.skills[0].attribution.clone());
    for credit in credits {
        assert_eq!(
            [
                credit.upstream,
                credit.path,
                credit.version,
                credit.license,
                credit.copyright
            ],
            [
                "https://‹masked›@git.test/up",
                "a/‹masked›",
                "‹masked›",
                "‹masked›",
                "c ‹masked›"
            ]
        );
    }
    let collector = &declared.collectors[0];
    assert_eq!(
        collector.install.as_deref(),
        Some("curl -H '‹masked›' https://x.test/i\\nsh")
    );
    assert_eq!(collector.input_formats, ["‹masked›"]);
    assert_eq!(collector.requires, [KEY]);
    let command = &declared.surfaces.commands[0];
    assert_eq!(
        command.title, "t ‹masked›",
        "a host's front matter is a line"
    );
    assert_eq!(
        command.args[0].default_value.as_deref(),
        Some(&*format!("https://b:{KEY}@h.test/"))
    );
    assert_eq!(
        command.args[1].arg_type,
        specforge_protocol_types::CommandArgType::Enum {
            values: vec!["fast\u{200f}".into(), KEY.into()]
        }
    );
    let capability = &read["capabilities"][0];
    assert_eq!(capability["why"], "‹masked›", "{capability}");
    assert_eq!(capability["argv"], json!(["x", KEY]), "{capability}");
    assert_eq!(
        capability["config"]["template"],
        format!("[a]\n\tb = '{KEY}'\u{1b}\n"),
        "{capability}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_load_warning_quotes_a_declared_key_printable() {
    let mut handshake = serde_json::to_value(hostile().declaration().handshake).unwrap();
    handshake["sandbox_policy"] = json!({ "x\u{1b}]0;k\u{7}": true });
    let runtime = InProcessRuntime::new()
        .with(hostile)
        .answer_raw(EXT, "__handshake", ok(&handshake))
        .answer_raw_to(
            EXT,
            "__describe",
            json!({ "category": "entities" }),
            ok(&json!({ "category": "entities", "items": [{ "name": "x", "t\u{1b}y": true }] })),
        );
    let warnings = load_declaration(&runtime, EXT).unwrap().warnings;
    let codes: Vec<&str> = warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(codes, ["W153", "W138"]);
    for warning in &warnings {
        assert_eq!(printable(&warning.message), warning.message.as_str());
        assert!(warning.message.contains("\\u{1b}"), "{}", warning.message);
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_pass_answers_text_is_read_printable() {
    let answer = json!({
        "diagnostics": [{
            "code": "G1", "severity": "Warning",
            "message": format!("m{HOSTILE}"), "suggestion": format!("s{BIDI}")
        }],
        "summary": { "k\u{1b}": "v\u{7}" }
    });
    let runtime =
        InProcessRuntime::new()
            .with(hostile)
            .answer_raw(EXT, "__pass_audit", ok(&answer));
    let output = ExtensionCalls::new(&runtime)
        .run_pass(EXT, "audit", &ExtensionCalls::encode(&PassInput::default()))
        .unwrap();
    assert_eq!(output.summary.printable()["k\\u{1b}"], "v\\u{7}");
    let diagnostics = pass_diagnostics(EXT, output, |_| None);
    assert_eq!(diagnostics[0].message, format!("m{}", printable(HOSTILE)));
    assert_eq!(
        diagnostics[0].suggestion.as_deref(),
        Some(&*format!("s{}", printable(BIDI)))
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_verdicts_text_is_read_printable() {
    let verdict = json!({ "verdict": "fail", "field": "f\u{1b}", "value": "v\u{7}" });
    let runtime =
        InProcessRuntime::new()
            .with(hostile)
            .answer_raw(EXT, "validate__x", ok(&verdict));
    let got = ExtensionCalls::new(&runtime)
        .validate(EXT, "validate__x", &context())
        .unwrap();
    // The field is data, through the data door; the value is prose, through the display door.
    let specforge_wasm::Ruled::Fail { field, value } = got else {
        panic!("{got:?}");
    };
    assert_eq!(field.as_deref(), Some("f\\u{1b}"));
    assert_eq!(String::from(value.unwrap().printable()), "v\\u{7}");
}

/// An id with a credential's shape, which an answer names as data.
const ID: &str = "AKIASTORE00000000001";
/// A GitHub token an answer's words quote.
const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";

/// What a later step acts on is read as the guest wrote it (D-32(2)): a pass diagnostic's entity, a checker's probe
/// and its carry; the words beside them are prose a door masks.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn what_a_later_step_acts_on_is_read_exact() {
    let pass = json!({"diagnostics": [{
        "code": "G1", "severity": "Warning", "message": format!("see {KEY}"), "entity": ID
    }]});
    let plan = json!({"items": [{
        "id": 0,
        "findings": [{"code": "E093", "message": format!("see {KEY}")}],
        "probes": [{"probe": "fs.stat", "root": "project", "path": ID}],
        "carry": {"id": ID}
    }]});
    let runtime = InProcessRuntime::new()
        .with(hostile)
        .answer_raw(EXT, "__pass_audit", ok(&pass))
        .answer_raw(
            EXT,
            specforge_protocol_types::CHECK_VALUES_EXPORT,
            ok(&plan),
        );
    let calls = ExtensionCalls::new(&runtime);
    let output = calls
        .run_pass(EXT, "audit", &ExtensionCalls::encode(&PassInput::default()))
        .unwrap();
    let held = SourceSpan {
        file: "a.spec".into(),
        start_line: 1,
        start_col: 1,
        end_line: 1,
        end_col: 2,
    };
    let diagnostics = pass_diagnostics(EXT, output, |id| (id == ID).then(|| held.clone()));
    assert_eq!(diagnostics[0].subject(), Some(ID));
    assert_eq!(diagnostics[0].message, "see ‹masked›");
    let checked = calls.check_values(EXT, &Default::default()).unwrap();
    let item = checked.items[0].clone().written();
    assert_eq!(item.carry, Some(json!({"id": ID})));
    assert_eq!(
        serde_json::to_value(&item.probes).unwrap(),
        json!([{"probe": "fs.stat", "root": "project", "path": ID}])
    );
    assert_eq!(item.findings[0].message, "see ‹masked›");
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_call_failures_text_is_written_printable() {
    let trap = WasmCallResult::Trap(WasmTrapInfo {
        kind: "guest_error".into(),
        message: "x\u{1b}]0;t\u{7}\n= help: run it".into(),
        export_name: "collect__x".into(),
    });
    let runtime = InProcessRuntime::new()
        .with(hostile)
        .answer_raw(EXT, "collect__x", trap);
    let error = ExtensionCalls::new(&runtime)
        .collect(EXT, "collect__x", &Default::default())
        .unwrap_err();
    for text in [error.to_string(), error.diagnostic().message.to_string()] {
        assert_eq!(printable(&text), text.as_str(), "{text:?}");
        assert!(text.contains("\\u{1b}"), "{text:?}");
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_commands_and_tools_output_is_read_as_answered() {
    let command = json!({ "exit_code": 0, "stdout": "a\u{1b}[1mb\n", "stderr": "" });
    let tool = json!({ "t": "\u{1b}" });
    let runtime = InProcessRuntime::new()
        .with(hostile)
        .answer_raw(EXT, "cmd__hello", ok(&command))
        .answer_raw(EXT, "mcp__tool", ok(&tool));
    let calls = ExtensionCalls::new(&runtime);
    assert_eq!(
        calls
            .call_mcp_tool(EXT, "mcp__tool", &json!({}))
            .unwrap()
            .to_value(),
        tool
    );
    let output = calls
        .run_command(EXT, "cmd__hello", &command_input())
        .unwrap();
    assert_eq!(output.stdout, "a\u{1b}[1mb\n");
}

fn context() -> ValidatorContext {
    let wire = include_str!("wire/validate.input.json");
    serde_json::from_value(serde_json::from_str::<Value>(wire).unwrap()[1].clone()).unwrap()
}

fn command_input() -> specforge_protocol_types::CommandInput<specforge_protocol_types::RawGraph> {
    specforge_protocol_types::CommandInput {
        host: None,
        args: Default::default(),
        cwd: String::new(),
        format: Default::default(),
        today: String::new(),
        now: String::new(),
        nonce: String::new(),
        graph: specforge_protocol_types::RawGraph::new(r#"{"nodes":[],"edges":[]}"#.into())
            .unwrap(),
        evidence: Default::default(),
        revisions: Default::default(),
        state: None,
        files: Default::default(),
    }
}
