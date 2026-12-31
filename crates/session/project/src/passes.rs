//! Extension compiler passes: the input every `__pass_<name>` export
//! receives and how its answer is read. What an extension declares, and in
//! which order its passes run, is the registry build's
//! (`specforge_registry::RegistryBuild::passes`). Check-phase passes run with
//! every compile ([`crate::check_passes`]); the others under
//! `specforge analyze` (`specforge_ops::analysis::analyze`). Both phases run
//! their passes through [`run_extension_passes`]. Findings are standard host
//! diagnostics.

use specforge_common::remedy::printable;
use specforge_common::{Diagnostic, codes};
use specforge_diagnostics::{Codebook, Level, qualify};
use specforge_protocol_types::{PassInput, PassSeverity, TestResults, Trigger};
use specforge_wasm::{Encoded, ExtensionCalls, Passed};
use std::collections::{HashMap, HashSet};

use crate::baseline::Baseline;
use crate::delta::Delta;
use crate::file_reads::{self, FileSource};
use crate::report::TestReport;
use specforge_registry::{EntityRecord, EntitySnapshot};

/// What the passes of one run are given: the entity snapshot they read, and
/// what the phase has beside it. Each field is read: by [`pass_input`], and
/// `entities` also for the spans of findings.
pub struct PassContext<'a> {
    /// The graph's entity snapshot (ADR 0019): what the passes receive,
    /// each entity with its standing (who is exempt).
    pub entities: &'a EntitySnapshot,
    /// Parsed `--test-results` report, when provided; forwarded to extension
    /// passes (an extension's coverage pass scores proof from it; the host
    /// proves nothing, ADR 0394 D5).
    pub test_results: Option<&'a TestReport>,
    /// Entity ids whose formal claims the prove pass ENTAILED from the
    /// declared bounds (RES-25). `None` when the prove pass did not run;
    /// a proved claim discharges `verify property` obligations without
    /// executable tests.
    pub proved_claims: Option<&'a HashSet<String>>,
    /// The baseline, moves applied (ADR 0287): handed to a pass as `previous`, restricted to the kinds it names in
    /// `baseline`.
    pub previous: Option<&'a Baseline>,
    /// Where each judged rule stands on each entity (ADR 0290): handed to a pass on the entity, gated rules absent.
    pub judgements: Option<&'a crate::judged::Judgements>,
    /// Why a guard pass runs (ADR 0291): a gate the host is evaluating. Absent, a write (protocol 1.10.0).
    pub trigger: Option<&'a Trigger>,
    /// Where a pass that declares `reads` has its files read from (ADR 0293). Absent, such a pass is sent no
    /// `files`.
    pub files: Option<FileSource<'a>>,
    /// The recorded report, for a check, compute or guard pass that declares the `tests` input (protocol 1.11.0); an
    /// analyze pass is given `test_results` instead. Absent, no pass is sent a report it did not ask `analyze` for.
    pub reported: Option<&'a TestResults>,
    /// What changed since the run's base (ADR 0376 D6), taken once when a loaded pass declares the `delta` input:
    /// each pass that declares it is sent the part of its kinds. Absent, no pass is sent a delta.
    pub delta: Option<&'a Delta>,
}

impl<'a> PassContext<'a> {
    /// `entities`, and nothing beside them: what a compile has before it
    /// reads the baseline.
    pub fn of(entities: &'a EntitySnapshot) -> Self {
        Self {
            entities,
            test_results: None,
            proved_claims: None,
            previous: None,
            judgements: None,
            trigger: None,
            files: None,
            reported: None,
            delta: None,
        }
    }
}

// ── Extension-owned compiler passes (WASM-only migration, Phase 4) ─────────

/// Result of one extension-owned compiler pass.
pub struct ExtensionPassReport {
    /// `<extension>:<pass>` identifier.
    pub name: String,
    pub findings: Vec<Diagnostic>,
    pub summary: serde_json::Value,
}

/// The input every `__pass_<name>` export receives (the protocol's
/// `PassInput`): the entity snapshot's adapters (its entities and edges,
/// ADR 0019), the authored entities and the facts of the kinds `facts` names,
/// the pass's `facts` input (ADR 0353 D2), the test results and proved claims when the caller has
/// them, and what changed of the kinds `delta` names when the pass declares that input and the caller took the
/// delta (ADR 0376 D6). Each entity carries how the obligation rule sees it: `testable` is
/// its kind's flag (a kind that merely accepts `verify` statements, a
/// formal `property`, does not count), and `owes_none` says it owes no
/// obligations of its own (ADR 0004, D2-b), its standing's.
pub fn pass_input(input: &PassContext, facts: &[&str], delta: Option<&[&str]>) -> PassInput {
    let mut entities = input.entities.pass_entities(facts);
    if let Some(judgements) = input.judgements {
        for entity in &mut entities {
            entity.judgements = judgements.of(&entity.id).cloned().collect();
        }
    }
    PassInput {
        entities,
        edges: input.entities.pass_edges(facts),
        test_results: input.test_results.map(|r| r.results(input.entities)),
        proved_claims: input.proved_claims.map(sorted_ids),
        // Every kind: a pass is handed only the kinds it names ([`run_extension_passes`]).
        previous: None,
        trigger: input.trigger.cloned(),
        files: Default::default(),
        fact_stores: crate::facts::stores(input.entities),
        // Only the kinds the pass names, and only to a pass that declares the input.
        delta: delta
            .zip(input.delta)
            .map(|(kinds, d)| d.restricted_to(kinds)),
    }
}

/// The ids of `claims`, sorted.
fn sorted_ids(claims: &std::collections::HashSet<String>) -> Vec<String> {
    let mut ids: Vec<String> = claims.iter().cloned().collect();
    ids.sort();
    ids
}

/// The host diagnostics of `extension`'s pass `pass` answering `output`: in
/// canonical order, a span-less one naming an entity of `entities` given
/// that entity's place: a fact's first place in source, else its span (ADR
/// 0346 D3). Each finding's code is the extension's local code under
/// its namespace (`acme.lint/W001`; a first-party extension's stays bare), so
/// it never prints as core's or another extension's. A code the extension may
/// not report at the severity it gave (`Codebook::check`) is reported once, as
/// W150 after the findings; the findings themselves are kept. The file a finding's span names is exact when the project
/// holds it (an entity lies in it, or `files` finds it) and else prose, as a name that names nothing is (D-33(4)).
pub fn pass_findings(
    extension: &str,
    pass: &str,
    mut output: Passed,
    entities: &EntitySnapshot,
    files: Option<&FileSource<'_>>,
    codes: &Codebook,
) -> Vec<Diagnostic> {
    let held = |file: &str| {
        let lies_in = |entity: &EntityRecord| entity.place().file.as_str() == file;
        entities.records().iter().any(lies_in)
            || files.is_some_and(|files| files.disk.exists(&files.project_root.join(file)))
    };
    let spans = output
        .diagnostics
        .iter_mut()
        .filter_map(|d| d.span.as_mut());
    for span in spans {
        let shown = printable(&span.file);
        if shown != span.file.as_str() && !held(&span.file) {
            span.file = shown.into();
        }
    }
    let mut misused = code_misuse(codes, extension, pass, &output);
    let mut findings = specforge_wasm::pass_diagnostics(extension, output, |id| {
        entities.get(id).map(|(record, _)| record.place().clone())
    });
    for finding in &mut findings {
        // Where an extension's finding enters: its code says whether this machine decides it (ADR 0337 D7).
        finding.machine = codes.machine(extension, &finding.code);
        finding.code = qualify(extension, &finding.code);
    }
    findings.append(&mut misused);
    findings
}

/// W150 for each distinct (code, severity) of `output` that `extension`
/// may not report.
fn code_misuse(
    codes_of: &Codebook,
    extension: &str,
    pass: &str,
    output: &Passed,
) -> Vec<Diagnostic> {
    let mut seen = HashSet::new();
    let mut diagnostics = Vec::new();
    for finding in &output.diagnostics {
        let level = match finding.severity {
            PassSeverity::Error => Level::Error,
            PassSeverity::Warning => Level::Warning,
            PassSeverity::Info => Level::Info,
        };
        let Err(misuse) = codes_of.check(extension, &finding.code, level) else {
            continue;
        };
        if !seen.insert((finding.code.as_str(), level)) {
            continue;
        }
        diagnostics.push(
            Diagnostic::new(
                codes::W150,
                format!(
                    "extension '{extension}' pass '{pass}' reported '{}': {misuse}",
                    finding.code
                ),
            )
            .with_suggestion(misuse.suggestion()),
        );
    }
    diagnostics.sort_by(|a, b| a.message.cmp(&b.message));
    diagnostics
}

/// Run `passes`, in the order given (the caller picks the phase:
/// `check_passes` for a compile, `analyze_passes` for analyze), each on
/// `context`'s input with the facts and the delta kinds it declares, encoded once per distinct set of declared facts,
/// delta kinds and baseline kinds (ADR 0353 D4, ADR 0376 D6): one report per pass. A pass that fails
/// (it traps, answers what does not parse, or its input did not encode) has
/// a report of its own with one E028 finding and `failed` in its summary;
/// the others still run.
pub fn run_extension_passes<'p>(
    passes: impl IntoIterator<Item = &'p specforge_registry::DeclaredPass>,
    context: &PassContext,
    runtime: &dyn specforge_wasm::runtime::WasmRuntime,
    codes: &Codebook,
) -> Vec<ExtensionPassReport> {
    let passes: Vec<&specforge_registry::DeclaredPass> = passes.into_iter().collect();
    if passes.is_empty() {
        return Vec::new();
    }

    // A pass is sent the facts and the delta kinds it declares, and `previous` differs by the kinds it names: built
    // once per distinct (facts, delta kinds), and encoded once per distinct (facts, delta kinds, baseline kinds).
    type Declared = (Vec<String>, Option<Vec<String>>);
    let mut payloads: HashMap<Declared, PassInput> = HashMap::new();
    let mut encoded: HashMap<(Declared, Vec<String>), Encoded<PassInput>> = HashMap::new();
    let calls = ExtensionCalls::new(runtime);
    let mut memo = file_reads::Memo::default();

    let mut reports = Vec::new();
    for declared in passes {
        let report_name = declared.full_name();
        let pass = &declared.pass;
        let mut facts: Vec<String> = declared
            .inputs()
            .facts()
            .into_iter()
            .map(str::to_string)
            .collect();
        facts.sort();
        let delta = declared.inputs().delta().map(|kinds| {
            let mut kinds: Vec<String> = kinds.into_iter().map(str::to_string).collect();
            kinds.sort();
            kinds
        });
        let key = (facts, delta);
        let payload = payloads
            .entry(key.clone())
            .or_insert_with_key(|(facts, delta)| {
                let facts: Vec<&str> = facts.iter().map(String::as_str).collect();
                let delta: Option<Vec<&str>> = delta
                    .as_ref()
                    .map(|kinds| kinds.iter().map(String::as_str).collect());
                pass_input(context, &facts, delta.as_deref())
            });
        let entities_analyzed = payload.entities.len();
        let mut summary = serde_json::Map::new();
        summary.insert("extension".into(), declared.extension.clone().into());
        summary.insert("pass".into(), pass.name.clone().into());
        summary.insert("entities_analyzed".into(), entities_analyzed.into());
        // A pass that declares `files` inputs is given the facts of its files, one that declares `tests` the recorded
        // report, so its payload is its own (ADR 0293, ADR 0337 D2).
        let own;
        let tests = context.reported.filter(|_| declared.inputs().tests());
        let reads = declared.inputs().files();
        let input: &Encoded<PassInput> = match (context.files.as_ref(), reads.as_slice()) {
            (files, reads) if tests.is_some() || (files.is_some() && !reads.is_empty()) => {
                own = ExtensionCalls::encode(&PassInput {
                    previous: context
                        .previous
                        .filter(|_| !declared.baseline().is_empty())
                        .map(|b| b.pass_view(declared.baseline())),
                    files: files
                        .filter(|_| !reads.is_empty())
                        .map(|source| memo.read(reads, context.entities, source))
                        .unwrap_or_default(),
                    test_results: tests.cloned().or_else(|| payload.test_results.clone()),
                    ..payload.clone()
                });
                &own
            }
            _ => {
                let previous = context.previous.filter(|_| !declared.baseline().is_empty());
                let mut kinds = previous
                    .map(|_| declared.baseline().to_vec())
                    .unwrap_or_default();
                kinds.sort();
                encoded
                    .entry((key, kinds))
                    .or_insert_with_key(|(_, kinds)| match previous {
                        Some(baseline) => ExtensionCalls::encode(&PassInput {
                            previous: Some(baseline.pass_view(kinds)),
                            ..payload.clone()
                        }),
                        None => ExtensionCalls::encode(&*payload),
                    })
            }
        };
        let answer = calls.run_pass(&declared.extension, &pass.name, input);
        let findings = match answer {
            Ok(output) => {
                summary.extend(output.summary.printable());
                let refused = (!output.values.is_empty() && !declared.is_compute_phase())
                    .then_some(output.values.len());
                let mut findings = pass_findings(
                    &declared.extension,
                    &pass.name,
                    output,
                    context.entities,
                    context.files.as_ref(),
                    codes,
                );
                // Only a compute pass gives values (ADR 0287): once per pass, and ignored.
                if let Some(count) = refused {
                    findings.push(Diagnostic::new(
                        codes::W165,
                        format!(
                            "pass '{}' of '{}' answered {count} value(s), but is not a compute pass: they are ignored",
                            pass.name, declared.extension
                        ),
                    ));
                }
                findings
            }
            Err(error) => {
                summary.insert("failed".into(), true.into());
                vec![error.diagnostic()]
            }
        };
        reports.push(ExtensionPassReport {
            name: report_name,
            findings,
            summary: serde_json::Value::Object(summary),
        });
    }
    reports
}
