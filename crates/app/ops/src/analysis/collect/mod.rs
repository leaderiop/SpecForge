//! Test-result collection (ADR 0002).
//!
//! A runner extension declares a *collector*: the files that select it, the
//! command that runs its test runner, where the runner leaves its report,
//! and a pure `collect__<name>` export that maps the report to entity
//! results. The host does everything that touches the machine: it asks for
//! consent, runs the declared command, reads the report and merges the
//! extension's answer into `specforge-report.json`. The extension never
//! runs anything itself. A collector's `facts` (ADR 0327) are admitted and
//! keyed here ([`facts`]); the caller stores them with the plans.
//!
//! The CLI and MCP are adapters: they hand the operation who can be asked
//! (`crate::asking::Asking`), the machine it runs on ([`CollectorMachine`], ADR 0125) and this
//! machine's approvals (the `Consent` port, ADR 0335 D2), and present the [`Outcome`]. A collector's
//! command is its extension's process capability, run only through that extension's grant.

mod approval;
mod collector;
mod convention;
mod dispatch;
mod evidence;
mod facts;
mod merge;
mod order;
mod process;
mod told;
mod warnings;

pub use crate::machine::{
    CollectorCommand, CollectorMachine, REPORT_ENV, Ran, RunFailure, RunnerOutput,
};
use collector::detect;
pub use collector::{Collector, collectors, detected_here, uses_here};
use dispatch::dispatch_over;
pub use dispatch::{REPORT_BYTES_MAX, dispatch};
use evidence::{Evidence, Source};
pub use merge::MergeStats;
use merge::{KnownEntities, merge};
pub use process::ProcessMachine;
use specforge_common::remedy::Data;
pub use specforge_source::SyntaxWork;
pub use told::is_plain;

use crate::view::ProjectView;
use crate::{Caller, Held, OpError, OpErrorKind, Refusal};
use crate::{CollectedFacts, CollectedPlan, EditDocument};
use serde::Serialize;
use specforge_common::shape::Shape;
use specforge_common::{Code, Diagnostic, DiagnosticList, ProjectPath, codes};
use specforge_project::Environment;
use specforge_project::report::TestReport;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use specforge_project::report::REPORT_FILE;

// ── the whole flow ──────────────────────────────────────────────────────────

/// How to get each collector's report.
#[derive(Debug, Clone, Copy)]
pub enum Mode<'a> {
    /// Run the declared command (after approval), then read its report.
    Run(RunnerOutput),
    /// Read the report already at the declared location.
    NoRun,
    /// Read only these files (one collector only): nothing the collector declares about its report,
    /// capture or command is resolved or checked.
    Reports(&'a [PathBuf]),
}

/// A `collect` request: what to collect, and who decides and hears about
/// a command that runs.
pub struct Request<'a> {
    /// Collector name or extension; detected from project files when absent.
    pub runner: Option<&'a str>,
    pub mode: Mode<'a>,
    /// Told just before a collector's command runs.
    pub announce: &'a mut dyn FnMut(&Collector, &[String]),
    /// The caller's filter (ADR 0360): the one selected collector's run appends its declared filter arguments with
    /// this text, in that collector's own syntax. Refused before any command for a mode that runs nothing, more than
    /// one collector, a collector declaring no filter, or a text `filter_problem` refuses.
    pub filter: Option<&'a str>,
    /// What the collect may reach and who can be asked. Every file it reads or writes must land
    /// inside `caller.containment()` (ADR 0104 D3, ADR 0112 D2): the report, a collector's
    /// report files and its captured output; a name that lands outside is refused before any
    /// command runs, for every collector whose mode reads it. `caller.asking()` decides whether a collector's command may run; the consent
    /// store is read first (ADR 0110, ADR 0335 D2.4).
    pub caller: Caller<'a>,
}

/// A failure reported as diagnostic `code` (E058, E045).
fn fail(kind: OpErrorKind, code: Code, message: impl Into<String>) -> OpError {
    OpError::coded(kind, code, message)
}

/// What happened for one collector.
#[derive(Debug, Clone, Serialize, Shape)]
pub struct RunnerResult {
    pub name: Data<String>,
    pub extension: Data<String>,
    pub ran: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub files: usize,
    /// The test results it merged into the report: absent for a runner whose answer held none (facts only, a plan
    /// only, a skipped collector), so no output reports zero tests for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tests: Option<MergeStats>,
    /// The facts it answered and the host admitted (ADR 0327): stored, unless the collect was a dry run
    /// ([`CollectDocument::dry_run`]); none when it answered none, or they were refused (E116).
    pub facts: usize,
    /// What a writing collector's plan did to the project (ADR 0289), as `specforge.edit` reports an edit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<EditDocument>,
    /// Why a collector chosen by detection gave no evidence (its E045 message: no report, no captured output, a
    /// command that cannot start), so it was skipped and the others kept (ADR 0331, amending ADR 0125 D5); nothing
    /// of it is recorded, so it reports no run and no file. A collector `--runner` names, or the one the project
    /// enabled, fails with E045 instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_reason: Option<String>,
    /// What its `specforge:host/syntax` requests took (ADR 0353 D7): absent for a collector that parsed nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub syntax: Option<SyntaxWork>,
}

impl RunnerResult {
    /// `collector`, skipped for `why`, prose that may quote its declaration (D-33(1)): nothing ran, read or recorded.
    fn skipped(collector: &Collector, why: String) -> Self {
        Self {
            name: specforge_common::remedy::Data(collector.name.clone()),
            extension: specforge_common::remedy::Data(collector.extension.clone()),
            ran: false,
            exit_code: None,
            files: 0,
            tests: None,
            facts: 0,
            plan: None,
            skip_reason: Some(specforge_common::remedy::printable_lines(&why).into()),
            syntax: None,
        }
    }
}

/// The outcome of a successful collect.
#[derive(Debug)]
pub struct Outcome {
    /// The project the collect ran in: the document names the report from it.
    pub root: PathBuf,
    pub runners: Vec<RunnerResult>,
    pub diagnostics: Vec<Diagnostic>,
    /// The test report the collect wrote; `None` when no collector's answer changed it (a facts-only collect).
    pub report: Option<PathBuf>,
    /// Approvals given at a prompt that could not be remembered (the
    /// consent store could not be written), each with why.
    pub unsaved_approvals: Vec<String>,
    /// The plans writing collectors answered, for the caller to apply after the report is written (ADR 0289): the
    /// report is per machine and the plan is the project's, so they are separate writes. `collect` applies none
    /// (a plan is an `authoring` operation); see [`Outcome::with_applied`].
    pub plans: Vec<CollectedPlan>,
    /// The facts collectors answered and the host admitted, for the caller to store with the plans (ADR 0327).
    pub facts: CollectedFacts,
    /// Whether the caller only planned: it stored no fact and wrote no plan ([`Outcome::with_applied`]).
    pub dry_run: bool,
}

impl Outcome {
    /// The plans the caller applied, each under its runner's name, recorded on the runner's result; on a `dry_run`
    /// the caller stored no fact and wrote no plan, and the outcome says so.
    pub fn with_applied(mut self, applied: Vec<(String, EditDocument)>, dry_run: bool) -> Self {
        for (runner, document) in applied {
            if let Some(result) = self.runners.iter_mut().find(|r| r.name == runner) {
                result.plan = Some(document);
            }
        }
        self.plans.clear();
        self.facts = CollectedFacts::default();
        self.dry_run = dry_run;
        self
    }

    /// The document both surfaces answer with:
    /// `{status, runners, diagnostics, report}`.
    pub fn document(&self) -> CollectDocument {
        CollectDocument {
            status: CollectStatus::Collected,
            dry_run: self.dry_run,
            runners: self.runners.clone(),
            diagnostics: DiagnosticList::from(self.diagnostics.clone()),
            report: self
                .report
                .as_ref()
                .map(|report| ProjectPath::of(&self.root, report)),
        }
    }
}

/// What a collect answers with, on both surfaces.
#[derive(Debug, Clone, Serialize, Shape)]
pub struct CollectDocument {
    pub status: CollectStatus,
    /// A dry run: each runner's `facts` were collected and none stored, and no plan was written.
    pub dry_run: bool,
    pub runners: Vec<RunnerResult>,
    pub diagnostics: DiagnosticList,
    /// The merged test report the collect wrote, named from the project root; absent when it wrote none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<ProjectPath>,
}

/// A collect that finished says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Shape)]
#[serde(rename_all = "lowercase")]
pub enum CollectStatus {
    Collected,
}

/// Collect test results for the project the view was compiled from:
/// select collectors among its declarations', run (in `runtime`) or read
/// each one's report, map it through the extension to the view's entities
/// and merge the answer into `<root>/specforge-report.json`: a collector's answer is merged when it carries test
/// results or the report holds that runner's tests, and the report is written only when a merge changed it. The
/// facts collectors answer are admitted (E116) and keyed (I209) here, and stored by the caller with the plans. Every refusal that needs no run (a
/// report location or capture the mode reads, a command, an approval) is decided for every selected
/// collector before the first command runs (ADR 0125 D5, D7): each command runs through its extension's grant
/// (ADR 0335 D2), the approvals it needs settled with the request's `caller.asking()` and kept in `consent`; a
/// command the grant refuses is E090. Its `announce` is told just before a command runs. The machine runs the
/// commands. Without a root, or at a root that holds no project: `no_project`.
pub fn collect(
    view: &ProjectView,
    request: Request,
    machine: &dyn CollectorMachine,
    consent: &dyn specforge_effects::Consent,
) -> Result<Outcome, Refusal<CollectField>> {
    let root = view.project_root()?;
    if !view.env().config_found() {
        return Err(OpError::no_project(format!(
            "no specforge project at {} (no specforge.json at or above it)",
            root.display()
        ))
        .into());
    }
    let Request {
        runner,
        mode,
        announce,
        filter,
        caller,
    } = request;
    let (asking, containment) = (caller.asking(), caller.containment());
    let known = &KnownEntities::of(view.entities());
    let available = collectors(view.registries().declarations());
    let git = view.env().git();
    let (selected, chosen) = select(
        &available,
        runner,
        root,
        git.as_deref(),
        publishes(view.env(), &mode),
    )?;
    if let Mode::Reports(_) = mode
        && selected.len() > 1
    {
        let names: Vec<&str> = selected.iter().map(|c| c.name.as_str()).collect();
        return Err(fail(
            OpErrorKind::PreconditionFailed,
            codes::E058,
            format!(
                "report files need one collector, but {} apply here; name the runner that wrote them",
                names.join(", ")
            ),
        )
        .into());
    }

    // Ordered, and a cycle refused, before anything runs (ADR 0345 D3).
    let selected = order::ordered(selected)?;
    if let Some(text) = filter {
        filterable(&selected, mode, text)?;
    }

    // Held before anything runs: what is read and what is written is the file checked here.
    let report_file = containment
        .resolve(&root.join(REPORT_FILE))
        .map_err(OpError::from)?;
    let mut report = load_report(&report_file);
    let loaded = serde_json::to_string(&report).expect("report serialization cannot fail");
    let mut merged = false;
    let mut stores = Vec::new();
    let mut runners = Vec::new();
    let mut plans: Vec<CollectedPlan> = Vec::new();
    // Reported whether or not this run needs an approval (ADR 0335 D2.5): `--yes` and a report-only run say it too.
    let mut diagnostics: Vec<Diagnostic> = consent
        .list()
        .err()
        .map(|error| crate::consent::unusable_store(&error))
        .into_iter()
        .collect();
    let mut unsaved_approvals = Vec::new();
    // Decided for every collector before anything runs (ADR 0125 D5): a refusal that needs no run never
    // follows an earlier collector's command.
    let planned = selected
        .into_iter()
        .map(|collector| {
            Source::plan(collector, mode, filter, root, containment)
                .map(|source| (collector, source))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    approval::settle_runs(view, &planned, asking, consent, &mut unsaved_approvals)?;
    let mut served = order::Served::new(root, containment, &available);
    // The syntax cache writes that failed over every collector, and the first one's error: W200 once.
    let (mut unwritten, mut unwritable) = (0, None);
    // A report glob is listed by the walk `Input::files` globs take (ADR 0389), over the plain disk.
    let project = view.env().file_source(&specforge_registry::PlainDisk);
    for (collector, source) in planned {
        let Evidence {
            files,
            stdout,
            exit_code,
            ran,
            unread,
        } = match source.gather(
            collector,
            root,
            containment,
            &project,
            machine,
            &mut *announce,
        ) {
            Ok(evidence) => evidence,
            // Detection chose it, so the project did not ask for it: no evidence skips it (ADR 0331).
            Err(error) if chosen == Chosen::Detected && error.code == codes::E045.id() => {
                runners.push(RunnerResult::skipped(collector, error.message));
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        diagnostics.extend(warnings::unread(collector, &unread));

        let lent = crate::extension::lend::port_call(
            view,
            caller,
            &collector.extension,
            specforge_protocol_types::Operation::Collect,
        );
        let mut collected = dispatch_over(
            view.runtime().map(|r| r.as_ref()),
            collector,
            &files,
            stdout.as_deref(),
            Some(view),
            lent.clone(),
            served.facts(collector, &mut diagnostics),
        )
        .map_err(|error| {
            let mut failed = OpError::of(OpErrorKind::Internal, error.diagnostic());
            // A failure has no diagnostics of its own: what a guest was refused, this collector or an earlier one,
            // goes with its message, or failing would hide it.
            let earlier = diagnostics.iter().filter(|d| codes::E090.matches(&d.code));
            for denial in earlier.chain(&error.denials) {
                failed.message.push_str(&format!("\n{denial}"));
            }
            failed
        })?;
        diagnostics.extend(warnings::warned(collector, &collected.warnings));
        let mut syntax = None;
        if let Some(lent) = lent {
            diagnostics.extend(lent.take_denials());
            let work = lent.take_syntax_work();
            unwritten += work.unwritten;
            unwritable = unwritable.or(work.unwritable.clone());
            if work.parsed + work.cached > 0 {
                diagnostics.push(read_syntax(collector, &work));
                syntax = Some(work);
            }
        }
        let (by_convention, diags) = convention::resolve(&collected.unlinked, known);
        diagnostics.extend(diags);
        let by_convention_count = by_convention.iter().map(|e| e.test_results.len()).sum();
        collected.entity_results.extend(by_convention);
        // A facts-only or plan-only answer is not merged: it would create a report, or empty a runner's, for nothing.
        let merges = !collected.entity_results.is_empty()
            || !collected.unlinked.is_empty()
            || report.results.values().any(|entity| {
                entity
                    .tests
                    .iter()
                    .any(|t| t.runner.as_deref() == Some(collector.name.as_str()))
            });
        let tests = merges.then(|| {
            merged = true;
            let (stats, diags) = merge(&mut report, &collector.name, &collected, known);
            diagnostics.extend(diags);
            MergeStats {
                by_convention: by_convention_count,
                ..stats
            }
        });
        let admitted = facts::admitted(
            view,
            root,
            collector,
            std::mem::take(&mut collected.facts),
            &mut diagnostics,
        );
        served.answered(collector, &admitted.facts);
        let stored = admitted.facts.len();
        if !admitted.facts.is_empty() {
            stores.push(admitted);
        }
        if let Some(plan) = collected.plan.take() {
            plans.push(CollectedPlan {
                runner: collector.name.clone(),
                extension: collector.extension.clone(),
                writes: collector.writes,
                plan,
            });
        }
        runners.push(RunnerResult {
            name: specforge_common::remedy::Data(collector.name.clone()),
            extension: specforge_common::remedy::Data(collector.extension.clone()),
            ran,
            exit_code,
            files: files.len(),
            tests,
            facts: stored,
            plan: None,
            skip_reason: None,
            syntax,
        });
    }
    // Every failed write carries its error, so a count without one is none.
    if let Some(why) = unwritable {
        diagnostics.push(unwritable_cache(unwritten, &why));
    }

    // An entry no collect touched for its age goes; a prune that cannot remove one only keeps it longer.
    view.env().syntax().cache().prune(
        std::time::SystemTime::now(),
        specforge_source::CACHE_MAX_AGE,
    );
    let changed =
        serde_json::to_string(&report).expect("report serialization cannot fail") != loaded;
    let report = if merged && changed {
        Some(save_report(&report_file, &report)?)
    } else {
        None
    };
    let facts = CollectedFacts {
        key: if stores.is_empty() {
            String::new()
        } else {
            facts::key(view, &mut diagnostics)
        },
        stores,
    };
    Ok(Outcome {
        root: root.to_path_buf(),
        runners,
        diagnostics,
        report,
        unsaved_approvals,
        plans,
        facts,
        dry_run: false,
    })
}

/// Whether a caller's filter `text` can narrow this collect (ADR 0360): it runs (no `--no-run`, no `--report`), one
/// collector is selected, that collector declares filter arguments, and `filter_problem` finds nothing in the text.
/// Each refusal is E058, about the filter, before any command runs.
fn filterable(
    selected: &[&Collector],
    mode: Mode<'_>,
    text: &str,
) -> Result<(), Refusal<CollectField>> {
    let refused = |message: String| -> Refusal<CollectField> {
        fail(OpErrorKind::InvalidInput, codes::E058, message).about(CollectField::Filter)
    };
    if !matches!(mode, Mode::Run(_)) {
        return Err(refused(
            "a filter narrows the tests a collector's command runs, and this collect reads a report without running \
             one; drop the filter or let the command run"
                .to_string(),
        ));
    }
    let [collector] = selected else {
        let names: Vec<&str> = selected.iter().map(|c| c.name.as_str()).collect();
        return Err(refused(format!(
            "a filter is in one collector's syntax, but {} apply here; name the runner it is for",
            names.join(", ")
        )));
    };
    if collector.filter.exact().is_empty() {
        return Err(refused(format!(
            "collector '{}' of {} declares no filter, so its command cannot be narrowed",
            collector.name, collector.extension
        )));
    }
    if let Some(problem) = specforge_protocol_types::filter_problem(text) {
        return Err(refused(format!(
            "{problem}; give the collector's own filter syntax"
        )));
    }
    Ok(())
}

/// I214: what `collector`'s syntax requests read (ADR 0353 D7).
fn read_syntax(collector: &Collector, work: &SyntaxWork) -> Diagnostic {
    Diagnostic::new(
        codes::I214,
        format!(
            "collector '{}' read {} source files: {} parsed, {} from the syntax cache",
            collector.name,
            work.parsed + work.cached,
            work.parsed,
            work.cached
        ),
    )
}

/// W200: the syntax cache did not take `unwritten` parsed files, the first for `why` (ADR 0353 D7).
fn unwritable_cache(unwritten: usize, why: &str) -> Diagnostic {
    let dir = specforge_source::CACHE_DIR;
    Diagnostic::new(
        codes::W200,
        format!(
            "the syntax cache at {dir} could not be written for {unwritten} parsed files ({why}): the next collect \
             parses them again"
        ),
    )
    .with_suggestion(format!("make {dir} writable, or remove what is in its way"))
}

/// The field of a collect request a refusal can be about (ADR 0072).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectField {
    /// `Request::runner`: the collector asked for.
    Runner,
    /// `Request::filter`: the tests the collector's command runs.
    Filter,
}

/// How [`select`] chose the collectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chosen {
    /// `--runner` named it, or it is the one the project enabled: no evidence is E045.
    Named,
    /// Their detection files are present: one with no evidence is skipped (ADR 0331).
    Detected,
}

/// The collectors to use: the one `runner` names, else every collector
/// whose detection files are present (a repository asked of `git`), and with `publish` every collector that reads the
/// checks' outcomes. A runner no collector answers to is invalid input about the runner (E058).
fn select<'a>(
    available: &'a [Collector],
    runner: Option<&str>,
    root: &Path,
    git: Option<&dyn specforge_effects::git::Git>,
    publish: bool,
) -> Result<(Vec<&'a Collector>, Chosen), Refusal<CollectField>> {
    if available.is_empty() {
        return Err(fail(
            OpErrorKind::PreconditionFailed,
            codes::E058,
            "no enabled extension provides a collector; enable one (e.g. `specforge add @rust/source`)",
        )
        .into());
    }
    let names = || {
        available
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    if let Some(runner) = runner {
        return available
            .iter()
            .find(|c| c.name == runner || c.extension == runner)
            .map(|c| (vec![c], Chosen::Named))
            .ok_or_else(|| {
                fail(
                    OpErrorKind::InvalidInput,
                    codes::E058,
                    format!("unknown runner '{runner}' (available: {})", names()),
                )
                .about(CollectField::Runner)
            });
    }
    let mut detected = detect(available, root, git);
    let (publishers, runners): (Vec<&Collector>, Vec<&Collector>) =
        available.iter().partition(|c| c.reads_outcomes());
    let published = publishers.into_iter().filter(|_| publish);
    // A project that enabled a single runner chose it: detection only
    // decides between several (vitest configured inside vite.config.ts,
    // for one, has no file of its own to detect).
    if let ([], [only]) = (detected.as_slice(), runners.as_slice()) {
        return Ok((
            std::iter::once(*only).chain(published).collect(),
            Chosen::Named,
        ));
    }
    if detected.is_empty() {
        let published: Vec<&Collector> = published.collect();
        if !published.is_empty() {
            return Ok((published, Chosen::Named));
        }
        return Err(fail(
            OpErrorKind::PreconditionFailed,
            codes::E058,
            format!(
                "no collector detected in {}; name the collector to use (available: {})",
                root.display(),
                names()
            ),
        )
        .into());
    }
    detected.extend(published);
    Ok((detected, Chosen::Detected))
}

/// Whether a plain `collect` adds the collectors that read the checks' outcomes: never to a reports run.
fn publishes(env: &Environment, mode: &Mode<'_>) -> bool {
    env.config().checks.publish && !matches!(mode, Mode::Reports(_))
}

/// Whether this `collect` selects a collector that reads the checks' outcomes: only then does the compile it reads owe
/// the values phase (ADR 0336 D5). A selection that fails reads none, and `collect` reports it.
pub fn reads_outcomes(
    env: &Environment,
    root: &Path,
    runner: Option<&str>,
    mode: &Mode<'_>,
) -> bool {
    let available = collectors(env.registries().declarations());
    let git = env.git();
    select(
        &available,
        runner,
        root,
        git.as_deref(),
        publishes(env, mode),
    )
    .is_ok_and(|(selected, _)| selected.iter().any(|c| c.reads_outcomes()))
}

/// The report `collect` merges new results into: `specforge-report.json`,
/// or an empty report when it's missing or unreadable. Unlike the views that
/// score coverage (`CompiledProject::recorded`), collect is the writer: it
/// replaces a report it cannot read.
fn load_report(file: &Held) -> TestReport {
    file.read()
        .ok()
        .and_then(|bytes| TestReport::parse(&file.at, &bytes).ok())
        .unwrap_or(TestReport {
            runner: None,
            results: BTreeMap::new(),
        })
}

/// Write `specforge-report.json`, replacing it atomically where it is held.
fn save_report(file: &Held, report: &TestReport) -> Result<PathBuf, OpError> {
    let json = specforge_common::remedy::json_file(report, true);
    file.replace(json).map_err(|e| {
        OpError::coded(
            OpErrorKind::of_io(&e),
            codes::E056,
            format!("failed to write {}: {e}", file.named.display()),
        )
    })?;
    Ok(file.at.clone())
}

#[cfg(test)]
mod tests;
