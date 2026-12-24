//! A value an extension declares reaches the program it is for as it was declared (D-34(1), the owner's "Exact values,
//! strict names"), through the loader: before, a line break in an argument was written `\u{a}`, so a two-line `sh -c`
//! script ran as one wrong command and exited 0. The real loader, the real runner, a real `sh`.
#![cfg(unix)]

use std::sync::Arc;

use specforge_effects::testing::{self, MemoryConsent};
use specforge_effects::{
    EffectJournal, EffectsCeiling, Grant, Ports, ProcessRequest, Provenance, Roots,
};
use specforge_extension_sdk::prelude::*;
use specforge_ops::analysis::collect::collectors;
use specforge_protocol_types::Operation;
use specforge_test_macros::test as specforge_test;
use specforge_wasm::protocol::load_declaration;
use specforge_wasm::testing::InProcessRuntime;
use specforge_wasm::{Limits, PortCall, PortSession};

use specforge_project::testing::TestProject;

const EXT: &str = "@t/lines";
/// One command a line, a tab in one of them, and an exit code only the last line gives.
const SCRIPT: &str = "echo one\nprintf 'a\\tb\t%s\\n' two\nexit 3";
const TEMPLATE: &str = "[out]\n\tpath = \"{report}\"\n";

fn declare() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
    c.collector("lines", |k| {
        k.run(&["sh", "-c", SCRIPT])
            .report("out/lines.txt")
            .collect(|_: &CollectInput| Ok(CollectOutput::default()));
    });
    c.collector("configured", |k| {
        k.run(&["runner", "{config}"])
            .config("runner.toml", TEMPLATE)
            .report("out/configured.txt")
            .collect(|_: &CollectInput| Ok(CollectOutput::default()));
    });
    c
}

#[specforge_test(requirement = "FEATURE-128")]
fn a_two_line_script_runs_whole_for_the_host_and_for_a_guest() {
    let runtime = InProcessRuntime::new().with(declare);
    let declaration = load_declaration(&runtime, EXT).unwrap().declaration;

    // The host's own run of a collector's command.
    let collector = collectors(std::slice::from_ref(&declaration)).remove(0);
    assert_eq!(collector.run.exact(), &["sh", "-c", SCRIPT]);
    let [program, args @ ..] = collector.run.exact().as_slice() else {
        panic!("no program");
    };
    let ran = std::process::Command::new(program)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(ran.status.code(), Some(3), "{ran:?}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "one\na\tb\ttwo\n");

    // A guest's run: its capability admits the script it declared, and the runner gets it.
    let dir = tempfile::tempdir().unwrap();
    let roots = Roots::new(dir.path(), dir.path());
    let grant = Grant::decide(
        &declaration,
        &Provenance::third_party(b"x"),
        &EffectsCeiling::default(),
        &roots,
        &MemoryConsent::approving_everything(),
    );
    // The line a person approves is one line, whatever the script holds.
    let approved = grant.capabilities()[0].summary();
    assert_eq!(
        approved,
        format!(
            "{}, runs in the caller's environment less credentials, the extension may run it itself, on input it \
             writes, with what any program needs of the environment, never a credential, reports to out/lines.txt, \
             which it reads as $SPECFORGE_REPORT; a file there is replaced",
            r#"process sh -c "echo one\nprintf 'a\\tb\t%s\\n' two\nexit 3""#
        )
    );
    let ports = Ports {
        process: Arc::new(specforge_process::Runner),
        ..testing::ports()
    };
    let call = PortCall::online(&ports, EffectJournal::detached(), roots, grant, Vec::new());
    let output = PortSession::effectful(EXT, Operation::Collect, Some(call), Limits::CEILING)
        .process_run(ProcessRequest {
            argv: ["sh", "-c", SCRIPT].map(String::from).to_vec(),
            ..ProcessRequest::default()
        })
        .expect("the capability grants its own script");
    assert_eq!(output.exit_code, Some(3));
    assert_eq!(output.stdout, b"one\na\tb\ttwo\n");
}

#[specforge_test(requirement = "FEATURE-128")]
fn a_config_file_s_template_keeps_its_lines() {
    let runtime = InProcessRuntime::new().with(declare);
    let declaration = load_declaration(&runtime, EXT).unwrap().declaration;
    let port = &declaration.capabilities[1].port;
    let specforge_protocol_types::PortScope::Process(process) = port else {
        panic!("{port:?}");
    };
    let config = process.config.as_ref().map(|config| &*config.template);
    assert_eq!(config, Some(TEMPLATE));
}

/// An extension whose kind has a field that takes `text` alone, by default or as its one allowed value.
fn allowing(text: &str) -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
    c.raw_category(
        specforge_extension_sdk::DeclaredCategory::Entities,
        serde_json::json!([{"name": "card", "keyword": "card", "testable": false, "singleton": false,
            "supports_verify": false, "has_body_parser": false, "open_fields": false,
            "fields": [{"name": "tone", "field_type": "enum", "enum_values": [text]}]}]),
    );
    c
}

/// An allowed value loads when, and only when, an entity can be written with it (D-35(7)): a `.spec` file holds no
/// control or bidirectional character raw but a tab and a line break, and a quoted value has no escape for another.
#[specforge_test(requirement = "FEATURE-028")]
fn an_allowed_value_loads_only_when_a_spec_file_can_hold_it() {
    let odd = (0u32..0x20)
        .chain(0x7f..0xa1)
        .chain([0x61c, 0x200b, 0x200e, 0x200f])
        .chain(0x2028..0x2030)
        .chain(0x2065..0x206a)
        .chain([0xfeff, 0x1f600]);
    let (mut held, mut refused) = (0, 0);
    for c in odd.filter_map(char::from_u32) {
        let text = format!("a{c}b");
        let declared = text.clone();
        let runtime = InProcessRuntime::new().with(move || allowing(&declared));
        let loaded = load_declaration(&runtime, EXT);
        let written = specforge_graph::field_form::spell::quoted(&text);
        let project = TestProject::new().enabling(&[EXT]).file(
            "spec/a.spec",
            format!("card c \"C\" {{\n  tone {written}\n}}\n"),
        );
        let compiled =
            project.compile_in(Arc::new(InProcessRuntime::new().with(|| allowing("other"))));
        let codes: Vec<_> = compiled
            .diagnostics()
            .iter()
            .map(|d| d.code.clone())
            .collect();
        let read = !codes.iter().any(|code| code == "E001");
        assert!(
            !codes.is_empty(),
            "{c:?}: the value is not the allowed one, or is not read"
        );
        assert_eq!(read, loaded.is_ok(), "{c:?}: {codes:?}");
        match loaded {
            Ok(_) => held += 1,
            Err(why) => {
                refused += 1;
                let why = why.to_string();
                assert!(
                    why.contains("field 'tone': its enum_values 'a\\"),
                    "{c:?}: {why}"
                );
                assert!(why.contains("no .spec file can hold"), "{c:?}: {why}");
            }
        }
    }
    assert!(held > 3 && refused > 60, "{held} {refused}");
}
