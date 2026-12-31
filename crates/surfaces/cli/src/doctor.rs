use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal};
use crate::terminal::{Stream, Terminal};
use serde::Serialize;
use specforge_ops::analysis::doctor::on_path::{self, OnPath};
use specforge_ops::analysis::doctor::{
    About, BinaryIssue, DoctorDocument, DoctorReport, Finding, FindingStatus, Part, diagnose,
};
use specforge_ops::extension::Status;
use specforge_ops::solver::Z3;
use specforge_ops::view::ProjectView;
use specforge_ops_registry::{CredentialHealth, CredentialLevel, CredentialLine, User};

// `specforge doctor`'s command line.
#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(flatten)]
    project: crate::project::ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

/// What `specforge doctor --format json` prints: the project's report and
/// the user's registry credentials, which only the CLI shows (ADR 0029 D3a),
/// and what it says of the `specforge` on PATH, when anything (ADR 0326 D4).
#[derive(Serialize)]
struct Printed<'a> {
    #[serde(flatten)]
    report: DoctorDocument,
    credentials: &'a [CredentialLine],
    credentials_failures: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    specforge_on_path: Option<&'a Finding>,
}

impl Args {
    /// `specforge doctor`: the shared project health report (extensions and
    /// their enhancements, conflicts, shadowed keywords, installed
    /// binaries) plus registry credential health. Exit 1 on any
    /// error-level finding or credential failure.
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let project = match self.project.compile(ports) {
            Ok(project) => project,
            Err(error) => return Refusal::of(self.output.format).report(terminal, &error),
        };
        let view = ProjectView::of(&project);
        let hosts: Vec<_> = specforge_ops::host::Host::ALL
            .iter()
            .filter_map(|host| specforge_hosts::renderer(*host))
            .collect();
        let renderers: Vec<&dyn specforge_ops::host::HostRenderer> =
            hosts.iter().map(AsRef::as_ref).collect();
        let caller = crate::caller::of(false, self.output.format, terminal);
        let process = std::sync::Arc::clone(&ports.process);
        let consent = view
            .root()
            .map(specforge_ops::consent::UserConsent::user)
            .unwrap_or_else(specforge_ops::consent::UserConsent::of_home);
        let report = diagnose(&view, &Z3::new(process.clone(), Z3::DEFAULT_TIMEOUT))
            .with_hosts(specforge_ops::host::diagnose::findings(
                &view, &renderers, caller,
            ))
            .with_grants(&view, &consent)
            .with_tools(&view, &*process);
        let credentials = User::current(std::sync::Arc::clone(&ports.git)).credential_health();
        let found = OnPath::find(std::env::var_os("PATH").as_deref(), &*process);
        let path_binary = on_path::finding(found.as_ref(), &view);

        match self.output.format {
            OutputFormat::Json => {
                terminal.json(&Printed {
                    report: report.document(),
                    credentials: &credentials.lines,
                    credentials_failures: credentials.failures,
                    specforge_on_path: path_binary.as_ref(),
                });
            }
            OutputFormat::Human => terminal.write_document(
                Stream::Out,
                &render_human(&report, path_binary.as_ref(), &credentials),
            ),
        }

        // Doctor checks the project and the user's credentials: both must
        // pass.
        Exit::of_verdict(report.ok() && credentials.failures == 0)
    }
}

/// The human report: one section per report part, the `specforge` on PATH when doctor says anything of it,
/// then credentials.
fn render_human(
    report: &DoctorReport,
    on_path: Option<&Finding>,
    credentials: &CredentialHealth,
) -> String {
    let mut out = String::new();
    macro_rules! line {
        () => { out.push('\n') };
        ($($arg:tt)*) => {{ out.push_str(&crate::shown::held(format_args!($($arg)*))); out.push('\n'); }};
    }
    // The config itself, when doctor has something to say about it (E069,
    // or no specforge.json at the root).
    let config: Vec<_> = report.about(Part::Config).collect();
    if !config.is_empty() {
        line!("Configuration:");
        for finding in config {
            finding_lines(&mut out, finding);
        }
        line!();
    }

    // The lock file, when it exists and cannot be read (E033).
    let lock: Vec<_> = report.about(Part::Lock).collect();
    if !lock.is_empty() {
        line!("Lock file:");
        for finding in lock {
            finding_lines(&mut out, finding);
        }
        line!();
    }

    line!("Extensions ({}):", report.extensions.len());
    if report.extensions.is_empty() {
        line!("  none");
    }
    for ext in &report.extensions {
        let version = ext
            .version
            .as_deref()
            .map(|v| format!(" {v}"))
            .unwrap_or_default();
        let status = match ext.status {
            Status::Loaded => String::new(),
            other => format!(" [{}]", other.as_str()),
        };
        // An entry's name and a file entry's source (its path) are as specforge.json writes them: on one line.
        line!(
            "  {}{version} ({}){status} — {} enhancement(s)",
            crate::shown::line(&ext.name),
            crate::shown::line(&ext.source),
            ext.enhancement_count
        );
        for read in &ext.inputs {
            line!("      reads {}", read.line());
        }
        for capability in &ext.capabilities {
            line!("      may {}", crate::grants::capability_line(capability));
        }
    }
    if !report.roots.is_empty() {
        line!();
        line!("Named roots:");
        for root in &report.roots {
            line!("  {}", crate::grants::root_line(root));
        }
    }

    line!();
    line!("Enhancements by entity kind:");
    if report.enhancements.is_empty() {
        line!("  none");
    }
    for (kind, entries) in &report.enhancements {
        line!("  {kind}:");
        for entry in entries {
            let mut contributed: Vec<String> =
                entry.fields.iter().map(ToString::to_string).collect();
            contributed.extend(entry.edge_types.iter().map(|e| format!("edge {e}")));
            if let Some(kinds) = &entry.verify_kinds {
                let kinds: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
                contributed.push(format!("verify [{}]", kinds.join(", ")));
            }
            line!("    {}: {}", entry.extension, contributed.join(", "));
        }
    }

    line!();
    line!("Conflicts:");
    let mut conflicts = report.conflicts().peekable();
    if conflicts.peek().is_none() {
        line!("  none");
    }
    for conflict in conflicts {
        finding_lines(&mut out, conflict);
    }

    line!();
    line!("Shadowed constructs:");
    let mut shadowed = report.shadowed().peekable();
    if shadowed.peek().is_none() {
        line!("  none");
    }
    for (keyword, shadow) in shadowed {
        line!("  '{keyword}' [{}] {}", shadow.code, shadow.check);
    }

    line!();
    line!("Peer requirements:");
    let mut peers = report.about(Part::Peer).peekable();
    if peers.peek().is_none() {
        line!("  all satisfied");
    }
    for problem in peers {
        finding_lines(&mut out, problem);
    }

    line!();
    line!(
        "Installed binaries ({} lock entr{} checked):",
        report.installed_count,
        if report.installed_count == 1 {
            "y"
        } else {
            "ies"
        }
    );
    let mut binaries = report.about(Part::Binary).peekable();
    if binaries.peek().is_none() {
        line!("  Every binary matches the hash its lock entry pins.");
    }
    for finding in binaries {
        let About::Binary { issue } = &finding.about else {
            continue;
        };
        match issue {
            BinaryIssue::MissingBinary { name } => {
                line!("  [MISSING] {name} — .wasm binary not found");
            }
            BinaryIssue::StaleHash {
                name,
                expected,
                actual,
            } => line!(
                "  [STALE] {} — hash mismatch (expected {}, got {})",
                name,
                &expected[..8.min(expected.len())],
                &actual[..8.min(actual.len())]
            ),
        }
    }

    line!();
    line!("Extension load:");
    // A missing or changed binary is listed above, once, with its remedy.
    let mut loads = report
        .about(Part::Load)
        .chain(report.about(Part::StructuralOnly))
        .peekable();
    if loads.peek().is_none() {
        line!("  none");
    }
    for finding in loads {
        finding_lines(&mut out, finding);
    }

    // What the registry build and the providers say about the setup.
    for (title, part) in [
        ("Providers", Part::Providers),
        ("Declarations", Part::Declaration),
        ("Registries", Part::Registry),
        ("Rules", Part::Rule),
        ("Surfaces", Part::Surface),
        ("Toolchain", Part::Toolchain),
        ("Tools", Part::Tools),
        ("Grants", Part::Grants),
        ("Hosts", Part::Host),
    ] {
        let mut findings = report.about(part).peekable();
        if findings.peek().is_none() {
            continue;
        }
        line!();
        line!("{title}:");
        for finding in findings {
            finding_lines(&mut out, finding);
        }
    }
    // What the hosts' hooks and MCP server run.
    if let Some(finding) = on_path {
        line!();
        line!("specforge on PATH:");
        finding_lines(&mut out, finding);
    }
    let errors = report
        .findings
        .iter()
        .filter(|f| f.status == FindingStatus::Error)
        .count();
    line!();
    if errors == 0 {
        line!("No issues found.");
    } else {
        line!("{errors} issue(s) found.");
    }

    if !credentials.lines.is_empty() || credentials.signing_key_present {
        line!();
        line!("Registry credentials:");
        for credential in &credentials.lines {
            let tag = match credential.level {
                CredentialLevel::Error => "ERROR",
                CredentialLevel::Warning => "WARN",
                CredentialLevel::Ok => "ok",
            };
            line!("  [{tag}] {}", credential.text);
        }
        if credentials.signing_key_present {
            line!("  [ok] signing key present");
        } else {
            line!("  [ok] signing key: not created yet (generated on first publish)");
        }
    }
    out
}

/// A finding as two lines: `  [TAG] [CODE] check`, then its remedy.
fn finding_lines(out: &mut String, finding: &Finding) {
    let tag = match finding.status {
        FindingStatus::Error => "ERROR",
        FindingStatus::Warn => "WARN",
        FindingStatus::Info => "INFO",
    };
    // A finding quotes a diagnostic's message and help: escaped as every human renderer escapes them.
    out.push_str(&crate::shown::held(format_args!(
        "  [{tag}] [{}] {}\n",
        finding.code, finding.check
    )));
    out.push_str(&crate::shown::held(format_args!(
        "    fix: {}\n",
        finding.remediation
    )));
}

#[cfg(test)]
mod tests {
    use super::*;
    use specforge_test_macros::test as specforge_test;

    /// An extension of `name` declaring the kind `feature` and the edge type
    /// `uses`.
    fn declaring_feature_and_uses(name: &str) -> specforge_protocol_types::ExtensionDeclaration {
        specforge_protocol_types::ExtensionDeclaration {
            handshake: specforge_protocol_types::HandshakeResponse {
                name: name.into(),
                version: "1.0.0".into(),
                ..Default::default()
            },
            entities: vec![specforge_protocol_types::EntityKindDescriptor {
                name: "feature".into(),
                ..Default::default()
            }],
            edges: vec![specforge_protocol_types::EdgeTypeDescriptor {
                label: "uses".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn doctor_names_each_declared_read() {
        let mut declaration = declaring_feature_and_uses("acme");
        declaration.passes = vec![specforge_protocol_types::CompilerPassDescriptor {
            name: "scan".into(),
            inputs: vec![specforge_protocol_types::Input::Files(
                specforge_protocol_types::FileRead {
                    name: "env".into(),
                    glob: Some(".env*".into()),
                    text: true,
                    ..Default::default()
                },
            )],
            ..Default::default()
        }];
        let project = specforge_project::testing::Assembled::over(
            specforge_registry::build_registries(vec![declaration]),
        );
        let report = specforge_ops::analysis::doctor::diagnose(
            &ProjectView::of(project.compiled()),
            &specforge_ops::testing::ScriptedSolver::ready(),
        );

        let shown = render_human(
            &report,
            None,
            &CredentialHealth {
                lines: Vec::new(),
                failures: 0,
                signing_key_present: false,
            },
        );

        assert!(
            shown.contains("      reads pass:scan env: .env* (with text)\n"),
            "{shown}"
        );
    }

    /// The plain render groups each enhancement under the kind it targets, the kinds sorted, naming the extension and
    /// what it adds; the extension's row counts its enhancements.
    #[test]
    fn doctor_groups_enhancements_under_their_target_kind() {
        let render = |enhancements| {
            let mut enhancer = declaring_feature_and_uses("@acme/notes");
            enhancer.entities.clear();
            enhancer.edges.clear();
            enhancer.enhancements = enhancements;
            let project =
                specforge_project::testing::Assembled::over(specforge_registry::build_registries(
                    vec![declaring_feature_and_uses("acme"), enhancer],
                ));
            let report = specforge_ops::analysis::doctor::diagnose(
                &ProjectView::of(project.compiled()),
                &specforge_ops::testing::ScriptedSolver::ready(),
            );
            let none = CredentialHealth {
                lines: Vec::new(),
                failures: 0,
                signing_key_present: false,
            };
            let row = report.extensions.iter().find(|e| e.name == "@acme/notes");
            let count = row.expect("the enhancer's row").enhancement_count;
            (render_human(&report, None, &none), count)
        };
        let adding =
            |kind: &str, field: &str| specforge_protocol_types::EntityEnhancementDescriptor {
                target_kind: kind.into(),
                fields: vec![specforge_protocol_types::FieldDescriptor {
                    name: field.into(),
                    ..Default::default()
                }],
                ..Default::default()
            };

        let (shown, count) = render(vec![adding("module", "owner"), adding("feature", "note")]);
        let (bare, none) = render(Vec::new());

        assert_eq!((count, none), (2, 0));
        let row = shown.lines().find(|l| l.starts_with("  @acme/notes "));
        assert!(
            row.is_some_and(|l| l.ends_with(" — 2 enhancement(s)")),
            "{shown}"
        );
        assert!(
            shown.contains(
                "Enhancements by entity kind:\n  feature:\n    @acme/notes: note\n  module:\n    @acme/notes: owner\n"
            ),
            "{shown}"
        );
        assert!(
            bare.contains("Enhancements by entity kind:\n  none\n")
                && !bare.contains("@acme/notes: "),
            "{bare}"
        );
    }

    // No shipped builtin set produces an extension conflict (all of them
    // together compile clean), so the conflicts come in at the registry
    // build's seam: two declarations that claim one kind and one edge type.
    #[specforge_test(requirement = "FEATURE-021")]
    fn doctor_reports_conflicts_with_a_resolution_suggestion() {
        let project = specforge_project::testing::Assembled::over(
            specforge_registry::build_registries(vec![
                declaring_feature_and_uses("acme"),
                declaring_feature_and_uses("@code/core"),
            ]),
        );
        let view = ProjectView::of(project.compiled());
        let report = specforge_ops::analysis::doctor::diagnose(
            &view,
            &specforge_ops::testing::ScriptedSolver::ready(),
        );

        let conflicts: Vec<_> = report.about(Part::Conflict).collect();
        let codes: Vec<&str> = conflicts.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(codes, ["E026", "W018"]);
        // No suggestion of its own: the catalogued explanation stands in.
        assert!(
            conflicts[0]
                .remediation
                .ends_with("Rename the conflicting kind keyword."),
            "{:?}",
            conflicts[0]
        );
        // The diagnostic's own suggestion wins.
        assert!(
            conflicts[1]
                .remediation
                .starts_with("Two extensions register an edge type"),
            "{:?}",
            conflicts[1]
        );
        assert!(!report.ok(), "an error-level conflict fails doctor");

        let none = CredentialHealth {
            lines: Vec::new(),
            failures: 0,
            signing_key_present: false,
        };
        let human = render_human(&report, None, &none);
        let section = &human[human.find("Conflicts:").expect("conflicts section")..];
        assert!(
            section.contains("[ERROR] [E026] entity kind 'feature'")
                && section.contains("'@code/core'"),
            "{human}"
        );
        assert!(
            section.contains("fix: Two extensions register the same entity kind keyword"),
            "{human}"
        );
        assert!(section.contains("[WARN] [W018]"), "{human}");
        assert!(
            section.contains("fix: Two extensions register an edge type"),
            "{human}"
        );
        assert!(human.contains("1 issue(s) found."), "{human}");
    }
}
