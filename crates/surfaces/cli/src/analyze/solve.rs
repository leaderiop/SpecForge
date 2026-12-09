//! `analyze --prove` through a solve, in process: the line's flags build the solver, a declared bound reaches z3, an
//! unsatisfiable set of bounds fails the verdict (E046) and `--prove-timeout` stops a running solve. No surviving
//! builtin declares a field with the bound proof role, so the bounds are the in-process `@test/bounds`'s `limit`.
//! The real-z3 cases need z3 on PATH, as ops' do (CI installs it).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::Parser;
use specforge_common::codes;
use specforge_effects::Ports;
use specforge_effects::process::{Ceiling, Output, Process, ProcessOutcome};
use specforge_extension_sdk::prelude::*;
use specforge_ops::analysis::analyze::{AnalyzeOutcome, analyze};
use specforge_ops::solver::{Availability, Solver};
use specforge_ops::view::ProjectView;
use specforge_project::CompiledProject;
use specforge_protocol_types::ProcessRequest;
use specforge_test_macros::test as specforge_test;
use specforge_wasm::testing::InProcessRuntime;

use super::Args;
use crate::outcome::{Exit, OutputFormat};
use crate::terminal::{Facts, Terminal};

const EXT: &str = "@test/bounds";

/// Bounds that can never both hold.
const IMPOSSIBLE: &str = "    latency < 100ms\n    latency > 500ms\n";

#[derive(Parser)]
struct Line {
    #[command(flatten)]
    args: Args,
}

/// `@test/bounds`: the kind `limit`, whose `metric` holds bounds the solver assumes.
fn bounds() -> InProcessRuntime {
    InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
        c.kind("limit", |k| {
            k.keyword("limit");
            k.field("metric", |f| {
                f.field_type(FieldType::String).proof_role("bound");
            });
        });
        c
    })
}

/// A project on `@test/bounds` holding one limit whose metric is `lines`, compiled.
fn compiled(lines: &str) -> (tempfile::TempDir, CompiledProject) {
    let dir = tempfile::TempDir::new().unwrap();
    let config = serde_json::json!({"name": "p", "version": "0.1.0", "extensions": [EXT]});
    std::fs::write(dir.path().join("specforge.json"), config.to_string()).unwrap();
    specforge_installed::testing::install(dir.path(), &bounds(), &[EXT]);
    let spec = format!("limit latency \"Latency\" {{\n  metric \"\"\"\n{lines}  \"\"\"\n}}\n");
    std::fs::write(dir.path().join("a.spec"), spec).unwrap();
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let compiled = CompiledProject::compile(&root, Some(Arc::new(bounds())));
    (dir, compiled)
}

/// What `specforge analyze <flags>` decides over `lines`, its solver run by `ports`: the exit and the prove pass's
/// findings' codes and messages.
fn analyzed(lines: &str, flags: &[&str], ports: &Ports) -> (Exit, Vec<(String, String)>) {
    let args = Line::try_parse_from(std::iter::once("analyze").chain(flags.iter().copied()))
        .expect("the flags parse")
        .args;
    let (_dir, project) = compiled(lines);
    let z3 = args.solver(ports);
    let (terminal, _) = Terminal::captured("", Facts::PIPED);
    let caller = crate::caller::of(false, OutputFormat::Json, &terminal);
    let outcome: AnalyzeOutcome =
        analyze(&ProjectView::of(&project), &args.options(&z3, caller)).expect("analyze runs");
    let prove = outcome
        .passes
        .iter()
        .find(|p| p.name == "prove")
        .expect("--prove runs the prove pass");
    let findings = prove
        .findings
        .iter()
        .map(|f| (f.code.to_string(), f.message.to_string()))
        .collect();
    (Exit::of_verdict(outcome.ok()), findings)
}

fn assert_z3_runs() {
    let args = Line::try_parse_from(["analyze", "--prove"]).unwrap().args;
    assert!(
        matches!(
            args.solver(&crate::ports()).availability(),
            Availability::Ready { .. }
        ),
        "z3 is required for this test: install it (brew install z3 / apt-get install z3); CI installs it"
    );
}

#[specforge_test(requirement = "FEATURE-124")]
fn contradictory_bounds_are_one_e046_and_fail_the_verdict() {
    assert_z3_runs();
    let (exit, findings) = analyzed(IMPOSSIBLE, &["--prove"], &crate::ports());
    assert_eq!(exit, Exit::Failed, "{findings:?}");
    assert!(
        findings
            .iter()
            .any(|(code, message)| codes::E046.matches(code) && message.contains("latency < 100ms")),
        "{findings:?}"
    );

    let (exit, findings) = analyzed(
        "    latency < 100ms\n    latency > 10ms\n",
        &["--prove"],
        &crate::ports(),
    );
    assert_eq!(exit, Exit::Passed, "{findings:?}");
    assert!(
        findings.iter().all(|(code, _)| !codes::E046.matches(code)),
        "{findings:?}"
    );
}

/// The runner, every request's program replaced by `program`: a fake z3 the solver finds as it finds z3.
struct Instead(PathBuf);

impl Process for Instead {
    fn run_within(
        &self,
        request: &ProcessRequest,
        dir: &Path,
        output: Output<'_>,
        ceiling: Ceiling,
    ) -> ProcessOutcome {
        let mut request = request.clone();
        request.argv[0] = self.0.display().to_string();
        specforge_process::Runner.run_within(&request, dir, output, ceiling)
    }
}

#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-124")]
fn the_prove_timeout_stops_a_running_solve() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::TempDir::new().unwrap();
    let fake = dir.path().join("z3");
    let script = "#!/bin/sh\n[ \"$1\" = \"--version\" ] && { echo \"Z3 version 4.13.0 - fake\"; exit 0; }\nsleep 30\n";
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let ports = Ports {
        process: Arc::new(Instead(fake)),
        ..crate::ports()
    };

    let started = std::time::Instant::now();
    let (exit, findings) = analyzed(IMPOSSIBLE, &["--prove", "--prove-timeout", "1"], &ports);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(exit, Exit::Passed, "a timed-out solve is a warning");
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(codes::W098.matches(&findings[0].0), "{findings:?}");
    assert!(
        findings[0]
            .1
            .starts_with("the SMT solver timed out after 1s"),
        "{findings:?}"
    );
}
