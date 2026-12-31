use crate::notes::Notes;
use crate::outcome::{Exit, OutputFormat, Refusal};
use crate::pick::{Picked, PickedOutputArg};
use crate::terminal::{Stream, Terminal};
use clap::builder::{PossibleValuesParser, TypedValueParser};
use specforge_common::{Diagnostic, Severity, diagnostic_summary, render_diagnostics};
use specforge_ops::analysis::check::{CheckOptions, check};
use specforge_ops::view::ProjectView;
use specforge_project::{LintProfile, SharedRuntime};
use std::sync::Arc;

// `specforge check`'s command line.
#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(flatten)]
    project: crate::project::ProjectArg,

    #[command(flatten)]
    effects: crate::effects::EffectsOption,

    /// Promote warnings to errors
    #[arg(long)]
    strict: bool,

    #[command(flatten)]
    output: PickedOutputArg,

    /// Extra lint profiles: inferred (I200/I202 from specforge-infer.json);
    /// pedantic is the default and adds nothing
    #[arg(
        long,
        value_delimiter = ',',
        value_parser = PossibleValuesParser::new(specforge_project::LINT_PROFILE_NAMES)
            .try_map(|name| name.parse::<specforge_project::LintProfile>())
    )]
    lint: Vec<LintProfile>,

    /// Show only diagnostics of this severity (after --strict); the exit
    /// code still judges everything reported
    #[arg(
        long,
        ignore_case = true,
        value_parser = PossibleValuesParser::new(specforge_ops::analysis::check::SEVERITY_NAMES)
            .try_map(|name| specforge_ops::analysis::check::parse_severity(&name))
    )]
    severity: Option<Severity>,

    /// Judge immutable and append-only history against the merge-base of this git revision and HEAD
    #[arg(long, value_name = "REV")]
    since: Option<String>,
}

impl Args {
    /// The check the flags ask for.
    fn options(&self) -> CheckOptions {
        CheckOptions {
            strict: self.strict,
            lint_profiles: self.lint.clone(),
            severity: self.severity,
            since: self.since.clone(),
            effects: None,
        }
    }

    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let format = match self.output.format(terminal) {
            Ok(format) => format,
            Err(exit) => return exit,
        };
        let runtime: SharedRuntime =
            Arc::new(specforge_component::ComponentRuntime::with_user_cache());
        let mode = crate::effects::mode(
            self.effects.effects,
            crate::effects::Command::Check,
            crate::asking::can_answer(format, terminal.facts()),
            terminal.facts().ci,
        );
        run_in(
            (&self.project, mode),
            runtime,
            (format, self.output.picked()),
            &self.options(),
            terminal,
            ports,
        )
    }
}

/// `specforge check` with the project's extensions running in `runtime`:
/// the check operation over what the compile reported, the diagnostics the
/// severity filter shows rendered, and the verdict over everything as the
/// exit code. With a pick, the JSON form prints only the values it reaches.
fn run_in(
    (project, mode): (&crate::project::ProjectArg, specforge_effects::EffectsMode),
    runtime: SharedRuntime,
    (format, picked): (OutputFormat, &Picked),
    options: &CheckOptions,
    terminal: &Terminal,
    ports: &specforge_effects::Ports,
) -> Exit {
    // Notes for a person: a JSON reader's stderr stays empty (ADR 0120).
    let notes = Notes::new(terminal, format);
    if options.lint_profiles.contains(&LintProfile::Pedantic) {
        notes.person(format_args!(
            "note: --lint pedantic is the default: info diagnostics are always reported"
        ));
    }
    // Since a revision, it is resolved before any pass runs, so the passes run once and the op's judgement since
    // it is this compile.
    let compiled = match &options.since {
        Some(revision) => project.compile_since(runtime, ports, mode, revision),
        None => project.compile_for(runtime, ports, mode),
    };
    let outcome = compiled.and_then(|compiled| {
        check(&ProjectView::of(&compiled), options)
            .map(|outcome| (compiled, outcome))
            .map_err(|refusal| refusal.error)
    });
    let (compiled, outcome) = match outcome {
        Ok(checked) => checked,
        // A revision git does not name is a usage error, as an unknown flag value is.
        Err(error) if error.code == specforge_ops::UNKNOWN_REVISION => {
            return Refusal::measuring(format).report(terminal, &error);
        }
        Err(error) => return Refusal::of(format).report(terminal, &error),
    };
    let shown: Vec<Diagnostic> = outcome.shown().into_iter().cloned().collect();

    match format {
        OutputFormat::Json => {
            let entries = specforge_common::diagnostics_json(
                &shown,
                ProjectView::of(&compiled).registries().codes(),
            );
            picked.print_json(terminal, &entries);
        }
        OutputFormat::Human => {
            let color = terminal.facts().color_err;
            if !shown.is_empty() {
                let sources = compiled.diagnostic_sources();
                let rendered = render_diagnostics(&shown, &sources, color);
                terminal.write_rendered(Stream::Err, &rendered);
            }
            // The summary counts everything reported, as the verdict does.
            let summary = diagnostic_summary(&outcome.reported, color);
            let summary = with_filter_note(&summary, outcome.severity);
            terminal.write_rendered(Stream::Err, &format!("{summary}\n"));
        }
    }

    // Strict already promoted warnings: errors alone decide.
    Exit::of_verdict(outcome.ok())
}

/// `summary` with `(showing <severity> only)` after its first line when a
/// severity filter hides the rest.
fn with_filter_note(summary: &str, severity: Option<Severity>) -> String {
    let Some(severity) = severity else {
        return summary.to_string();
    };
    let (first, rest) = match summary.split_once('\n') {
        Some((first, rest)) => (first, Some(rest)),
        None => (summary, None),
    };
    let mut out = format!("{first} (showing {severity} only)");
    if let Some(rest) = rest {
        out.push('\n');
        out.push_str(rest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Facts;
    use serde_json::json;
    use specforge_extension_sdk::prelude::*;
    use specforge_test_macros::test as specforge_test;
    use specforge_wasm::testing::InProcessRuntime;

    const EXT: &str = "@test/audit";

    /// An extension, in process, that declares the `gadget` kind and one
    /// check-phase pass, `audit`, which fails (E951) every gadget whose id
    /// starts with `bad`.
    fn audit_extension() -> InProcessRuntime {
        InProcessRuntime::new().with(|| {
            let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
            c.kind("gadget", |k| {
                k.keyword("gadget");
            });
            c.code("E951", |d| {
                d.title("Gadget fails the audit")
                    .explanation("A gadget the audit pass rejects.");
            });
            c.pass("audit", |p| {
                p.phase("check").run(|input: &PassInput| {
                    input
                        .entities
                        .iter()
                        .filter(|e| e.id.starts_with("bad"))
                        .map(|e| {
                            PassDiagnostic::new(
                                "E951",
                                PassSeverity::Error,
                                format!("gadget '{}' fails the audit", e.id),
                            )
                            .with_entity(&e.id)
                        })
                        .collect::<Vec<_>>()
                });
            });
            c
        })
    }

    fn project(spec: &str) -> tempfile::TempDir {
        let dir = tempfile::TempDir::new().unwrap();
        let config = json!({ "name": "p", "version": "0.1.0", "extensions": [EXT] });
        std::fs::write(dir.path().join("specforge.json"), config.to_string()).unwrap();
        specforge_installed::testing::install(dir.path(), &audit_extension(), &[EXT]);
        std::fs::write(dir.path().join("a.spec"), spec).unwrap();
        dir
    }

    #[specforge_test(requirement = "FEATURE-013")]
    fn check_reports_a_check_pass_and_exits_on_its_errors() {
        let clean = project("gadget good \"Good\" {\n}\n");
        let failing = project("gadget good \"Good\" {\n}\n\ngadget bad_one \"Bad\" {\n}\n");

        let human = |dir: &tempfile::TempDir| {
            let (terminal, capture) = Terminal::captured("", Facts::PIPED);
            let exit = run_in(
                (
                    &crate::project::ProjectArg::at(dir.path()),
                    specforge_effects::EffectsMode::Cached,
                ),
                std::sync::Arc::new(audit_extension()),
                (OutputFormat::Human, &Picked::default()),
                &CheckOptions::default(),
                &terminal,
                &crate::ports(),
            );
            (exit, capture)
        };
        let (exit, capture) = human(&clean);
        assert_eq!(exit, Exit::Passed);
        assert_eq!(capture.stdout(), "");
        let (exit, capture) = human(&failing);
        assert_eq!(exit, Exit::Failed, "the pass's error fails the check");
        // The pass's diagnostic and the summary go to stderr, nothing to stdout.
        assert!(capture.stderr().contains("E951"), "{}", capture.stderr());
        assert!(
            capture.stderr().trim_end().ends_with("1 error") || capture.stderr().contains("error"),
            "{}",
            capture.stderr()
        );
        assert_eq!(capture.stdout(), "");

        // What check reports is the compile's diagnostics, the pass's
        // among them with its code and severity.
        let reported = specforge_project::CompiledProject::compile(
            &specforge_common::ProjectRoot::of(failing.path()).unwrap(),
            Some(Arc::new(audit_extension())),
        )
        .diagnostics();
        let audit: Vec<_> = reported
            .iter()
            .filter(|d| d.code == "test.audit/E951")
            .collect();
        assert_eq!(audit.len(), 1, "{reported:?}");
        assert_eq!(audit[0].severity, specforge_common::Severity::Error);
    }
}
