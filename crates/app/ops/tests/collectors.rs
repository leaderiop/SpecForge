//! The runner extensions' collectors, read through the protocol from
//! their real Wasm blobs and dispatched by the host's collect flow.
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use std::sync::Arc;

use specforge_effects::testing::MemoryConsent;
use specforge_effects::{EffectsMode, Ports};
use specforge_ops::analysis::collect::{Mode, Outcome, Request, RunnerOutput, collect, collectors};
use specforge_ops::asking::Asking;
use specforge_ops::testing::ScriptedMachine;
use specforge_ops::{Caller, Containment};
use specforge_project::testing::TestProject;
use specforge_protocol_types::ExtensionDeclaration;
use specforge_wasm::protocol::load_declaration;

/// A Wasm runtime for a temp project enabling `ext_names`.
fn wasm_runtime_for(ext_names: &[&str]) -> specforge_component::ComponentRuntime {
    let runtime = specforge_component::ComponentRuntime::new();
    let names: Vec<String> = ext_names.iter().map(|name| name.to_string()).collect();
    specforge_component::builtins::load_builtins_for(&runtime, &names).unwrap();
    runtime
}

/// An extension's declaration, loaded through the protocol.
fn load_via_protocol(ext_name: &str) -> ExtensionDeclaration {
    let runtime = wasm_runtime_for(&[ext_name]);
    load_declaration(&runtime, ext_name).unwrap().declaration
}

/// The `(name, optional)` of every peer `manifest` declares.
fn peers(manifest: &ExtensionDeclaration) -> Vec<(&str, bool)> {
    manifest
        .peers()
        .iter()
        .map(|p| (p.name.as_str(), p.optional))
        .collect()
}

#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn vitest_declares_its_collector() {
    let manifest = load_via_protocol("@javascript/vitest");
    assert_eq!(
        peers(&manifest),
        [("@code/core", false), ("@javascript/source", false)],
        "code/core and javascript/source are required peers"
    );
    assert_eq!(manifest.collectors[0].input_formats, ["junit-xml"]);
    let collectors = collectors(std::slice::from_ref(&manifest));
    assert_eq!(collectors.len(), 1);
    let c = &collectors[0];
    assert_eq!(c.name, "javascript-vitest");
    assert_eq!(c.export, "collect__javascript_vitest");
    assert_eq!(c.detect, ["vitest.config.*", "vitest.workspace.*"]);
    assert_eq!(&c.run.exact()[..5], ["npx", "--no", "--", "vitest", "run"]);
    assert!(
        c.run
            .exact()
            .iter()
            .any(|a| a == "--outputFile.junit={report}")
    );
    assert_eq!(c.report(), Some(".specforge/reports/javascript-vitest.xml"));
}

#[specforge_test_macros::test(requirement = "FEATURE-004")]
#[specforge_test_macros::test(requirement = "FEATURE-077")]
fn node_test_declares_its_collector() {
    let manifest = load_via_protocol("@javascript/node-test");
    assert_eq!(
        peers(&manifest),
        [("@code/core", false)],
        "code/core is a required peer"
    );
    let collectors = collectors(std::slice::from_ref(&manifest));
    assert_eq!(collectors.len(), 1);
    let c = &collectors[0];
    assert_eq!(c.name, "node-test");
    assert_eq!(c.export, "collect__node_test");
    assert_eq!(c.detect, ["package.json"]);
    assert_eq!(
        c.run.exact(),
        &[
            "node",
            "--test",
            "--test-reporter=spec",
            "--test-reporter-destination=stdout",
            "--test-reporter=junit",
            "--test-reporter-destination={report}",
        ]
    );
    assert_eq!(c.report(), Some(".specforge/reports/node-test.xml"));
    assert_eq!(
        c.inputs,
        [specforge_protocol_types::Input::Files(
            specforge_protocol_types::FileRead {
                name: "packages".into(),
                glob: Some("**/package.json".into()),
                text: true,
                ..Default::default()
            }
        )]
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn rust_test_declares_its_collector() {
    let manifest = load_via_protocol("@rust/test");
    assert_eq!(
        peers(&manifest),
        [("@code/core", false), ("@rust/source", false)],
        "code/core and rust/source are required peers"
    );
    assert_eq!(manifest.collectors[0].input_formats, ["junit-xml"]);
    let collectors = collectors(std::slice::from_ref(&manifest));
    assert_eq!(collectors.len(), 1);
    let c = &collectors[0];
    assert_eq!(c.name, "rust-test");
    assert_eq!(c.export, "collect__rust_test");
    assert_eq!(c.detect, ["Cargo.toml"]);
    assert_eq!(&c.run.exact()[..3], ["cargo-nextest", "nextest", "run"]);
    assert_eq!(c.report(), Some(".specforge/reports/rust-test.xml"));
}

/// The Rust packs' fixture crate: its test `tests::adds` names the `@gsd/core` requirement `rs_mark_tests`.
const RUST_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rust-packs");

/// `@gsd/core` with its peer `@specforge/checks`, and `@rust/test` with the packs whose items it reads.
const RUST_TEST: [&str; 6] = [
    "@specforge/checks",
    "@gsd/core",
    "@code/core",
    "@rust/cargo",
    "@rust/source",
    "@rust/test",
];

/// Collect `runner` of `p` in `mode`, the disk lent as the CLI lends it and nothing run, and store its facts as the
/// surfaces do.
fn rust_stored(p: &TestProject, runner: &str, mode: Mode) -> Outcome {
    let compiled = p.compile();
    let view = specforge_ops::view::ProjectView::of(&compiled);
    // rust-source's reads go through the host's own reader.
    let ports = Ports {
        fs: Arc::new(specforge_fs::LocalFs),
        ..specforge_effects::testing::ports()
    };
    let consent = MemoryConsent::approving_everything();
    let containment = Containment::unbounded();
    let mut outcome = collect(
        &view,
        Request {
            runner: Some(runner),
            mode,
            announce: &mut |_, _| panic!("nothing runs"),
            filter: None,
            caller: Caller::new(&containment, Asking::Nobody).lending(
                &ports,
                &consent,
                EffectsMode::Online,
            ),
        },
        &ScriptedMachine::new(),
        &consent,
    )
    .map_err(|refusal| format!("{}: {}", refusal.error.code, refusal.error.message))
    .unwrap();
    let dry_run = false;
    specforge_ops::authoring::apply::apply_collected(
        &view,
        Vec::new(),
        std::mem::take(&mut outcome.facts),
        dry_run,
        specforge_ops::testing::caller(),
    )
    .unwrap();
    outcome
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
#[specforge_test_macros::test(requirement = "FEATURE-070")]
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn a_junit_test_naming_a_requirement_anchors_it() {
    let p = TestProject::copy_of(RUST_FIXTURE).enabling(&RUST_TEST);
    // The packages and items rust-test reads, recorded first, as a collect of every detected collector records them.
    for producer in ["rust-cargo", "rust-source"] {
        rust_stored(&p, producer, Mode::Run(RunnerOutput::Discard));
    }
    // nextest's recorded JUnit report of the fixture, given as the report: nothing runs.
    let reports = [p.root().join("junit.xml")];
    let outcome = rust_stored(&p, "rust-test", Mode::Reports(&reports));
    let runner = &outcome.runners[0];
    assert_eq!((runner.name.as_str(), runner.ran), ("rust-test", false));
    assert_eq!(runner.files, 1, "{outcome:?}");

    let compiled = p.compile();
    let view = specforge_ops::view::ProjectView::of(&compiled);
    let (found, _) = specforge_ops::read::navigate::anchors_of_entity(&view, "rs_mark_tests")
        .unwrap()
        .into_value_and_notices();
    let rows: Vec<(&str, &str, &str)> = found
        .implementations
        .iter()
        .map(|a| (a.fact_id.as_str(), a.collector.as_str(), a.via.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("rust:adder#tests::adds", "rust-test", "test.names"),
            ("rust:adder::tests::adds", "rust-source", "item.names"),
        ],
        "the report's test maps to the requirement its attribute names"
    );
}

/// `@javascript/node-test` and its required peer `@code/core`, whose kinds it writes.
const NODE_TEST: [&str; 2] = ["@code/core", "@javascript/node-test"];

/// The taskboard twin's three tests.
const TASKS: [&str; 3] = [
    "a task is added with the next id",
    "a task is completed by its id",
    "completing an unknown id throws",
];

/// node's JUnit report of `tests` in `<root>/test/tasks.test.js`, each `(name, failed)`, its files absolute as node
/// writes them.
fn tasks_xml(root: &std::path::Path, tests: &[(&str, bool)]) -> String {
    let file = root.join("test/tasks.test.js");
    let cases: String = tests
        .iter()
        .map(|(name, failed)| {
            let failure = if *failed {
                r#"<failure type="testCodeFailure" message="1 !== 2"/>"#
            } else {
                ""
            };
            format!(
                r#"<testcase name="{name}" time="0.000313" classname="test" file="{}">{failure}</testcase>"#,
                file.display()
            )
        })
        .collect();
    format!(r#"<?xml version="1.0" encoding="utf-8"?><testsuites>{cases}</testsuites>"#)
}

/// A project enabling `extensions` (node-test and its peer, and others), its root a package named `taskboard`.
fn node_project(extensions: &[&str]) -> specforge_project::testing::TestProject {
    specforge_project::testing::TestProject::new()
        .config(|c| c["name"] = "taskboard".into())
        .enabling(extensions)
        .file("package.json", r#"{"name":"taskboard","type":"module"}"#)
}

/// Collect `runner` (every detected collector when `None`) of `p`, running through `machine`, and store its facts as
/// the surfaces do.
fn collect_stored(
    p: &specforge_project::testing::TestProject,
    runner: Option<&str>,
    machine: &ScriptedMachine,
) -> Outcome {
    let compiled = p.compile();
    let view = specforge_ops::view::ProjectView::of(&compiled);
    let mut outcome = collect(
        &view,
        Request {
            runner,
            mode: Mode::Run(RunnerOutput::Discard),
            announce: &mut |_, _| {},
            filter: None,
            caller: specforge_ops::testing::caller(),
        },
        machine,
        &specforge_effects::testing::MemoryConsent::approving_everything(),
    )
    .unwrap();
    let facts = std::mem::take(&mut outcome.facts);
    let dry_run = false;
    specforge_ops::authoring::apply::apply_collected(
        &view,
        Vec::new(),
        facts,
        dry_run,
        specforge_ops::testing::caller(),
    )
    .unwrap();
    outcome
}

/// A machine whose one run writes `report` and exits with `exit_code`.
fn node_run(report: String, exit_code: i32) -> specforge_ops::testing::ScriptedMachine {
    use specforge_ops::testing::{ScriptedMachine, ScriptedRun};
    ScriptedMachine::new().answering(ScriptedRun {
        files: vec![("".into(), report)],
        exit_code: Some(exit_code),
        ..ScriptedRun::default()
    })
}

/// The `(id, status)` of every entity of `kind` the project compiles to now, its stored facts served.
fn facts_of(p: &specforge_project::testing::TestProject, kind: &str) -> Vec<(String, String)> {
    let compiled = p.compile();
    let mut found: Vec<(String, String)> = compiled
        .graph()
        .nodes_by_kind(kind)
        .into_iter()
        .map(|n| match n.fields.get("status") {
            Some(
                specforge_parser::FieldValue::String(s)
                | specforge_parser::FieldValue::Identifier(s),
            ) => (n.id.raw.to_string(), s.clone()),
            other => panic!("{:?} has no status: {other:?}", n.id),
        })
        .collect();
    found.sort();
    found
}

#[specforge_test_macros::test(requirement = "FEATURE-004")]
#[specforge_test_macros::test(requirement = "FEATURE-077")]
fn node_test_runs_with_both_reporters_and_its_report_path() {
    let p = node_project(&NODE_TEST);
    let machine = node_run(tasks_xml(p.root(), &TASKS.map(|t| (t, false))), 0);

    let outcome = collect_stored(&p, Some("node-test"), &machine);

    let argv = &machine.runs()[0].argv;
    assert_eq!(argv[..2], ["node", "--test"], "{argv:?}");
    let report_at = p.root().join(".specforge/reports/node-test.xml");
    assert!(
        argv.contains(&format!(
            "--test-reporter-destination={}",
            report_at.display()
        )),
        "the report path is expanded: {argv:?}"
    );
    let at = |a: &str| argv.iter().position(|b| b == a).unwrap();
    assert!(
        at("--test-reporter=spec") < at("--test-reporter=junit"),
        "{argv:?}"
    );
    assert_eq!(
        at("--test-reporter-destination=stdout"),
        at("--test-reporter=spec") + 1
    );
    let runner = &outcome.runners[0];
    assert!(runner.ran);
    assert_eq!((runner.files, runner.facts), (1, 6), "{outcome:?}");
}

#[specforge_test_macros::test(requirement = "FEATURE-004")]
#[specforge_test_macros::test(requirement = "FEATURE-077")]
fn a_failing_node_test_run_is_read_and_its_test_failed() {
    let p = node_project(&NODE_TEST);
    let tests = [(TASKS[0], false), (TASKS[1], true), (TASKS[2], false)];
    let machine = node_run(tasks_xml(p.root(), &tests), 1);

    let outcome = collect_stored(&p, Some("node-test"), &machine);

    let runner = &outcome.runners[0];
    assert!(runner.ran);
    assert_eq!(runner.exit_code, Some(1));
    let runs = facts_of(&p, "test_run");
    let failed: Vec<&str> = runs
        .iter()
        .filter(|(_, status)| status == "failed")
        .map(|(id, _)| id.as_str())
        .collect();
    assert_eq!(
        failed,
        ["run:js:taskboard/test/tasks.test.js#a task is completed by its id"],
        "{runs:?}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-004")]
#[specforge_test_macros::test(requirement = "FEATURE-077")]
fn node_tests_become_facts_named_after_their_package() {
    let p = node_project(&NODE_TEST);
    let machine = node_run(tasks_xml(p.root(), &TASKS.map(|t| (t, false))), 0);

    collect_stored(&p, Some("node-test"), &machine);

    let ids = TASKS.map(|t| format!("js:taskboard/test/tasks.test.js#{t}"));
    assert_eq!(
        facts_of(&p, "test"),
        ids.clone().map(|id| (id, "passed".to_string()))
    );
    assert_eq!(
        facts_of(&p, "test_run"),
        ids.map(|id| (format!("run:{id}"), "passed".to_string()))
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-004")]
#[specforge_test_macros::test(requirement = "FEATURE-077")]
fn a_package_json_selects_node_test_among_several_collectors() {
    let p = node_project(&[
        "@code/core",
        "@javascript/source",
        "@javascript/vitest",
        "@javascript/node-test",
    ]);
    let machine = node_run(tasks_xml(p.root(), &TASKS.map(|t| (t, false))), 0);

    let outcome = collect_stored(&p, None, &machine);

    // javascript-source is detected by the package.json too and runs no command; javascript-vitest has no config.
    let selected: Vec<&str> = outcome.runners.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(selected, ["javascript-source", "node-test"]);
    let ran: Vec<&str> = outcome
        .runners
        .iter()
        .filter(|r| r.ran)
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(ran, ["node-test"]);
    assert_eq!(machine.runs().len(), 1);
    assert_eq!(machine.runs()[0].argv[0], "node");
}

/// D-38(1): the command of every collector we ship, in projects of honest and of hostile names: what it is told holds
/// nothing but plain characters, is absolute (nextest and api-extractor read a relative path from a folder of their
/// own), and is the project's own report.
#[cfg(unix)]
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn every_shipped_collector_is_told_a_plain_path_of_its_report_in_a_project_of_any_name() {
    use specforge_ops::analysis::collect::{CollectorCommand, CollectorMachine, Ran, RunFailure};
    use specforge_ops::testing::Viewed;
    use specforge_project::testing::Assembled;
    use std::path::Path;
    use std::sync::Mutex;

    /// Writes the report where the command was told it goes, and keeps what it was told.
    struct Told(Mutex<Vec<String>>);
    impl CollectorMachine for Told {
        fn run(
            &self,
            command: &CollectorCommand<'_>,
            _: Option<&mut dyn std::io::Write>,
        ) -> Result<Ran, RunFailure> {
            let mut texts = command.argv.to_vec();
            for arg in command.argv {
                let path = arg
                    .split_once([':', '='])
                    .map_or(arg.as_str(), |(_, at)| at);
                if [".toml", ".json"].iter().any(|end| path.ends_with(end)) && !arg.contains("sbom")
                {
                    texts.extend(std::fs::read_to_string(path));
                }
            }
            let started = std::time::SystemTime::UNIX_EPOCH;
            let name = command.report.file_name().unwrap().to_str().unwrap();
            for text in &texts {
                for word in text.split(['"', '=', ' ', '\n']) {
                    if word.ends_with(name) && Path::new(word).is_absolute() {
                        std::fs::write(word, "told").unwrap();
                    }
                }
            }
            self.0.lock().unwrap().extend(texts);
            Ok(Ran {
                exit_code: Some(0),
                started,
            })
        }
    }

    let shipped = [
        "@rust/test",
        "@rust/coverage",
        "@rust/deps",
        "@javascript/vitest",
        "@javascript/jest",
        "@javascript/node-test",
        "@javascript/lint",
        "@javascript/api",
        "@javascript/deps",
    ];
    let mut told_one = Vec::new();
    for extension in shipped {
        let manifest = load_via_protocol(extension);
        for collector in collectors(std::slice::from_ref(&manifest)) {
            let template = collector.config.as_ref().map(|config| config.exact());
            let tells = (collector.run.exact().iter().chain(template))
                .any(|text| text.contains("{report}"));
            if !tells {
                continue;
            }
            told_one.push(collector.name.clone());
            for name in ["my app", "R&D", "it's mine", "\u{e9}", "x$(touch RAN)"] {
                let dir = tempfile::tempdir().unwrap();
                let root = dir.path().join(name);
                std::fs::create_dir(&root).unwrap();
                let config = r#"{"name": "demo"}"#;
                std::fs::write(root.join("specforge.json"), config).unwrap();
                let p = Assembled::assembling_at(&root, |root| {
                    specforge_project::Environment::assemble(
                        specforge_common::parse_project_config(
                            &root.join("specforge.json"),
                            config,
                        ),
                        specforge_installed::Installed::unread(root),
                        specforge_project::ExtensionLoad::In {
                            runtime: Arc::new(specforge_wasm::testing::InProcessRuntime::new()),
                            loaded: specforge_project::Loaded {
                                enabled: Vec::new(),
                                declarations: vec![manifest.clone()],
                            },
                        },
                    )
                });
                let machine = Told(Mutex::default());
                let done = collect(
                    &p.view(),
                    Request {
                        runner: Some(&collector.name),
                        mode: Mode::Run(RunnerOutput::Discard),
                        announce: &mut |_, _| {},
                        filter: None,
                        caller: Caller::new(&Containment::unbounded(), Asking::Yes),
                    },
                    &machine,
                    &MemoryConsent::default(),
                );
                let told = machine.0.into_inner().unwrap();
                let what = format!("{} in {name}: {told:?} {:?}", collector.name, done.err());
                assert!(!told.is_empty(), "{what}");
                assert!(!told.iter().any(|text| text.contains(name)), "{what}");
                let report = root.join(collector.report().unwrap());
                assert_eq!(std::fs::read_to_string(report).unwrap(), "told", "{what}");
            }
        }
    }
    assert!(told_one.len() >= 7, "{told_one:?}");
}
