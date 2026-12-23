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
        "process sh -c echo one\\u{a}printf 'a\\tb\\u{9}%s\\n' two\\u{a}exit 3"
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
