//! Check-phase extension passes: a pass declared with `phase: "check"`
//! runs inside every compile (one-shot and session), in its declared
//! order, and what it reports joins the compile's diagnostics; the build
//! cache is handed to it as `previous`.

use std::fs;
use std::sync::Arc;

use serde_json::{Value, json};
use specforge_common::{Diagnostic, Severity};
use specforge_extension_sdk::prelude::*;
use specforge_project::Buffer;
use specforge_project::testing::TestProject;
use specforge_test::prelude::*;
use specforge_wasm::testing::InProcessRuntime;

const EXT: &str = "@test/passes";

/// An extension, in process, that declares the `gadget` kind and five
/// passes, deliberately out of order:
/// - `second` (check, after `first`) and `first` (check) report nothing;
/// - `audit` (check) reports E951 for every gadget whose id starts with
///   `bad`, naming the entity and giving no span, W952 with an explicit
///   span-less, entity-less message, and W953 naming `ghost_gadget`, an
///   entity the graph does not hold;
/// - `boom` (check) panics, a trap;
/// - `report` (no phase) reports I950 for every gadget.
///
/// The runtime records every call with its input, oldest first.
pub(crate) fn passes_extension() -> InProcessRuntime {
    InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
        // `docs` names files: a project that attaches `@specforge/checks:file` to it reports a missing one (E016).
        c.kind("gadget", |k| {
            k.keyword("gadget");
            k.field("docs", |f| {
                f.field_type(FieldType::StringList);
            });
        });
        for (code, title) in [
            ("E951", "Gadget fails the audit"),
            ("W952", "The audit ran"),
            ("W953", "A gadget went missing"),
            ("I950", "Gadget reported"),
        ] {
            c.code(code, |d| {
                d.title(title).explanation("A finding of the test passes.");
            });
        }
        c.pass("second", |p| {
            p.after("first").phase("check").run(nothing);
        });
        c.pass("audit", |p| {
            p.after("resolve").phase("check").run(audit);
        });
        c.pass("report", |p| {
            p.after("resolve").run(report);
        });
        c.pass("boom", |p| {
            p.phase("check")
                .run(|_: &PassInput| -> Vec<PassDiagnostic> { panic!("the pass broke") });
        });
        c.pass("first", |p| {
            p.phase("check").run(nothing);
        });
        c
    })
}

fn nothing(_: &PassInput) -> Vec<PassDiagnostic> {
    Vec::new()
}

fn audit(input: &PassInput) -> PassOutput {
    let mut diagnostics: Vec<PassDiagnostic> = input
        .entities
        .iter()
        .filter(|e| e.kind == "gadget" && e.id.starts_with("bad"))
        .map(|e| {
            PassDiagnostic::new(
                "E951",
                PassSeverity::Error,
                format!("gadget '{}' fails the audit", e.id),
            )
            .with_entity(&e.id)
        })
        .collect();
    diagnostics.push(PassDiagnostic::warning("W952", "the audit ran"));
    // About an entity the graph does not hold.
    diagnostics
        .push(PassDiagnostic::warning("W953", "a gadget went missing").with_entity("ghost_gadget"));
    let mut summary = serde_json::Map::new();
    summary.insert("audited".to_string(), true.into());
    PassOutput {
        diagnostics,
        summary,
        values: Vec::new(),
    }
}

fn report(input: &PassInput) -> Vec<PassDiagnostic> {
    input
        .entities
        .iter()
        .filter(|e| e.kind == "gadget")
        .map(|e| {
            PassDiagnostic::new(
                "I950",
                PassSeverity::Info,
                format!("gadget '{}' reported", e.id),
            )
        })
        .collect()
}

/// The pass exports called so far, oldest first.
fn called(ext: &InProcessRuntime) -> Vec<String> {
    ext.calls()
        .into_iter()
        .filter(|c| c.export.starts_with("__pass_"))
        .map(|c| c.export)
        .collect()
}

/// The input the last call to `export` received.
fn last_input(ext: &InProcessRuntime, export: &str) -> Value {
    ext.calls()
        .into_iter()
        .rev()
        .find(|c| c.export == export)
        .map(|c| c.input)
        .unwrap_or_else(|| panic!("{export} was never called"))
}

fn gadgets(input: &Value) -> Vec<String> {
    input["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "gadget")
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect()
}

pub(crate) fn project(spec: &str) -> TestProject {
    TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[EXT])
        .installing_enabled()
        .file("a.spec", spec)
}

pub(crate) const SPEC: &str =
    "gadget good \"Good\" {\n  status active\n}\n\ngadget bad_one \"Bad\" {\n  status retired\n}\n";

fn with_code<'a>(diagnostics: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.code == code || d.code.ends_with(&format!("/{code}")))
        .collect()
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_check_pass_runs_on_every_compile() {
    let dir = project(SPEC);
    let ext = Arc::new(passes_extension());

    let compiled = dir.compile_in(ext.clone());

    let diagnostics = compiled.diagnostics();
    let audit = with_code(&diagnostics, "E951");
    assert_eq!(audit.len(), 1, "{diagnostics:?}");
    assert_eq!(audit[0].severity, Severity::Error);
    assert_eq!(audit[0].message, "gadget 'bad_one' fails the audit");
    let ran = with_code(&diagnostics, "W952");
    assert_eq!(ran.len(), 1, "{diagnostics:?}");
    assert_eq!(ran[0].severity, Severity::Warning);
    assert_eq!(
        gadgets(&last_input(&ext, "__pass_audit")),
        ["bad_one", "good"],
        "the pass sees the compiled entities"
    );

    // A second compile runs it again.
    ext.clear_calls();
    let again = dir.compile_in(ext.clone()).diagnostics();
    assert_eq!(with_code(&again, "E951").len(), 1, "{again:?}");
    assert!(called(&ext).contains(&"__pass_audit".to_string()));
}

/// A pass that names the entity a diagnostic is about: the name survives
/// as `Subject` data (attribution reads it, never the message), the span
/// is the entity's when the graph holds it, and none when it does not.
#[test]
fn a_pass_diagnostic_naming_an_entity_carries_it_as_data() {
    let dir = project(SPEC);
    let ext = Arc::new(passes_extension());
    let diagnostics = dir.compile_in(ext.clone()).diagnostics();

    let audit = with_code(&diagnostics, "E951")[0];
    assert_eq!(
        audit.data.as_deref(),
        Some(&specforge_common::DiagnosticData::Subject {
            entity: "bad_one".into()
        })
    );
    assert_eq!(audit.span.as_ref().map(|s| s.start_line), Some(5));
    let ghost = with_code(&diagnostics, "W953")[0];
    assert!(ghost.span.is_none(), "{ghost:?}");
    assert_eq!(
        ghost.data.as_deref().map(|d| d.entities()),
        Some(vec!["ghost_gadget"])
    );
    let ran = with_code(&diagnostics, "W952")[0];
    assert!(
        ran.data.is_none(),
        "a diagnostic naming nothing carries nothing"
    );
}

/// The file a pass's span names is exact when the project holds it, a spec file or any other, whatever its name looks
/// like, and prose when it holds none (D-33(4)): a name that names nothing is any text of the guest's.
#[specforge_test(requirement = "FEATURE-013")]
fn a_file_a_pass_names_is_exact_only_when_the_project_holds_it() {
    const SPEC_FILE: &str = "ASIAPACIFICSALES2024.spec";
    const DOC: &str = "docs/ASIAPACIFICSALES2025.md";
    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    fn naming(_: &PassInput) -> Vec<PassDiagnostic> {
        [SPEC_FILE, DOC, KEY]
            .into_iter()
            .map(|file| {
                PassDiagnostic::warning("W952", "named").with_span(PassSpan {
                    file: file.into(),
                    start_line: 1,
                    start_col: 1,
                    end_line: 1,
                    end_col: 2,
                })
            })
            .collect()
    }
    let dir = project(SPEC)
        .file(SPEC_FILE, "gadget third \"Third\" {\n}\n")
        .file(DOC, "x\n");
    let runtime = InProcessRuntime::new().with(|| {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
        c.kind("gadget", |k| {
            k.keyword("gadget");
        });
        c.pass("naming", |p| {
            p.phase("check").run(naming);
        });
        c
    });
    let diagnostics = dir.compile_in(Arc::new(runtime)).diagnostics();
    let mut files: Vec<&str> = with_code(&diagnostics, "W952")
        .iter()
        .map(|d| d.span.as_ref().unwrap().file.as_str())
        .collect();
    files.sort_unstable();
    assert_eq!(files, [SPEC_FILE, DOC, "‹masked›"], "{diagnostics:?}");
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_session_reports_check_pass_diagnostics_after_an_update() {
    let dir = project("gadget good \"Good\" {\n}\n");
    let ext = Arc::new(passes_extension());
    let mut session = dir.session_in(Arc::clone(&ext) as specforge_project::SharedRuntime);
    assert!(with_code(&session.project().diagnostics(), "E951").is_empty());

    let update = session.hold(&[Buffer::new(
        dir.root().join("a.spec"),
        "gadget good \"Good\" {\n}\n\ngadget bad_two \"Bad\" {\n}\n",
    )]);

    let audit = with_code(&update.diagnostics, "E951");
    assert_eq!(audit.len(), 1, "{:?}", update.diagnostics);
    assert_eq!(audit[0].message, "gadget 'bad_two' fails the audit");
    // The session reports what a fresh compile of the same sources does.
    fs::write(
        dir.root().join("a.spec"),
        "gadget good \"Good\" {\n}\n\ngadget bad_two \"Bad\" {\n}\n",
    )
    .unwrap();
    let fresh = dir.compile_in(ext.clone()).diagnostics();
    assert_eq!(as_set(&update.diagnostics), as_set(&fresh));
}

/// Diagnostics as their sorted full JSON: order-independent.
fn as_set(diagnostics: &[Diagnostic]) -> Vec<String> {
    let mut set: Vec<String> = diagnostics
        .iter()
        .map(|d| serde_json::to_string(d).unwrap())
        .collect();
    set.sort();
    set
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_pass_without_the_check_phase_runs_only_under_analyze() {
    let dir = project(SPEC);
    let ext = Arc::new(passes_extension());

    let compiled = dir.compile_in(ext.clone());
    assert!(
        !called(&ext).contains(&"__pass_report".to_string()),
        "{:?}",
        called(&ext)
    );
    assert!(with_code(&compiled.diagnostics(), "I950").is_empty());

    ext.clear_calls();
    let registries = compiled.environment().registries();
    let ctx = specforge_project::passes::PassContext::of(compiled.entities());
    let reports = specforge_project::passes::run_extension_passes(
        registries.analyze_passes(),
        &ctx,
        ext.as_ref(),
        registries.codes(),
    );
    let names: Vec<&str> = reports.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["@test/passes:report"], "analyze skips check passes");
    assert_eq!(reports[0].findings.len(), 2);
    assert_eq!(called(&ext), ["__pass_report"]);
}

#[specforge_test(requirement = "FEATURE-013")]
fn check_passes_run_in_their_declared_order() {
    let dir = project(SPEC);
    let ext = Arc::new(passes_extension());

    dir.compile_in(ext.clone());

    // `second` is declared first but runs after `first`; the others keep
    // their declaration order.
    assert_eq!(
        called(&ext),
        [
            "__pass_audit",
            "__pass_boom",
            "__pass_first",
            "__pass_second"
        ]
    );
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_trapping_check_pass_is_a_diagnostic() {
    let dir = project(SPEC);
    let ext = Arc::new(passes_extension());

    let diagnostics = dir.compile_in(ext.clone()).diagnostics();

    let failures: Vec<&Diagnostic> = with_code(&diagnostics, "E028")
        .into_iter()
        .filter(|d| {
            d.message
                .starts_with("compiler pass __pass_boom() of '@test/passes' trapped: ")
        })
        .collect();
    assert_eq!(failures.len(), 1, "{diagnostics:?}");
    assert_eq!(failures[0].severity, Severity::Error);
    assert!(
        failures[0].message.contains("unreachable"),
        "{}",
        failures[0].message
    );
    // The passes after it still ran.
    assert!(called(&ext).contains(&"__pass_second".to_string()));
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_pass_diagnostic_naming_an_entity_gets_its_span() {
    let dir = project(SPEC);
    let ext = Arc::new(passes_extension());

    let compiled = dir.compile_in(ext.clone());

    let diagnostics = compiled.diagnostics();
    let audit = with_code(&diagnostics, "E951");
    let entity_span = compiled
        .graph()
        .node("bad_one")
        .unwrap()
        .source_span
        .clone();
    assert_eq!(audit[0].span.as_ref(), Some(&entity_span));
    assert_eq!(entity_span.file.as_str(), "a.spec");
    // A diagnostic that names no entity keeps no span.
    assert_eq!(with_code(&diagnostics, "W952")[0].span, None);
}

/// What the coverage rule needs to read from each entity, read the way a
/// guest built with the SDK reads it: through the SDK's own `PassEntity`.
#[specforge_test(requirement = "FEATURE-013")]
fn the_pass_input_carries_each_entitys_exemption() {
    use specforge_extension_sdk::prelude::*;
    use specforge_wasm::testing::InProcessRuntime;
    use std::cell::RefCell;

    thread_local! {
        static SEEN: RefCell<Vec<(String, bool, bool)>> = const { RefCell::new(Vec::new()) };
    }
    fn extension() -> ContributionsBuilder {
        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@test/exempt", "1.0.0"));
        c.kind("gadget", |k| {
            k.keyword("gadget").testable(true).supports_verify(true);
            k.field("abstract", |f| {
                f.field_type(FieldType::Bool).exempts_obligations();
            });
        });
        // Only gadgets owe obligations: a widget is exempt by its kind.
        c.kind("widget", |k| {
            k.keyword("widget").testable(true);
        });
        c.code("W990", |d| {
            d.title("A test rule").explanation("A test rule's finding.");
        });
        c.rule("W990", |r| {
            r.check(CheckKind::NoVerifyStatements)
                .target_kind("gadget")
                .message_template("gadget '{id}' declares no obligations");
        });
        // The pass reads the SDK's PassInput: what it sees is recorded.
        c.pass("exempt", |p| {
            p.phase("check").run(|input: &PassInput| {
                SEEN.with(|seen| {
                    seen.borrow_mut().extend(
                        input
                            .entities
                            .iter()
                            .map(|e| (e.id.clone(), e.testable, e.owes_none)),
                    )
                });
                Vec::<PassDiagnostic>::new()
            });
        });
        c
    }

    let dir = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&["@test/exempt"])
        .installing_enabled()
        .file(
            "a.spec",
            "gadget owes \"Owes\" {\n  verify unit \"it works\"\n}\n\n\
             gadget free \"Free\" {\n  abstract true\n}\n\nwidget w \"W\" {\n}\n",
        );
    let runtime = InProcessRuntime::new().with(extension);

    dir.compile_in(Arc::new(runtime));

    let mut seen = SEEN.with(|seen| seen.borrow().clone());
    seen.sort();
    assert_eq!(
        seen,
        [
            ("free".to_string(), true, true),
            ("owes".to_string(), true, false),
            ("w".to_string(), true, true),
        ]
    );
}

/// A pass finding whose code the extension may not use is kept as given,
/// and one W150 is added per distinct (code, severity).
#[specforge_test(requirement = "FEATURE-013")]
fn a_pass_finding_with_a_code_it_may_not_use_is_reported() {
    let output = PassOutput {
        diagnostics: vec![
            PassDiagnostic::new("E001", PassSeverity::Info, "x"),
            PassDiagnostic::new("E001", PassSeverity::Info, "y"),
            // Catalogued below, at the level its letter states: not reported.
            PassDiagnostic::new("W950", PassSeverity::Warning, "fine"),
        ],
        summary: Default::default(),
        values: Vec::new(),
    };

    let mut book = specforge_diagnostics::Codebook::default();
    book.add(
        "@acme/squat",
        vec![specforge_diagnostics::ExtensionCode {
            local: "W950".to_string(),
            title: "t".to_string(),
            explanation: "e".to_string(),
            docs: None,
            machine: false,
            reported_while: None,
            settled_later: false,
            facts: Vec::new(),
        }],
    )
    .unwrap();
    let findings = specforge_project::passes::pass_findings(
        "@acme/squat",
        "audit",
        specforge_wasm::Passed::from(output),
        &specforge_registry::EntitySnapshot::default(),
        None,
        &book,
    );

    // Under its namespace: the squatter's `E001` is never core's.
    let codes: Vec<_> = findings.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "acme.squat/E001",
            "acme.squat/E001",
            "acme.squat/W950",
            "W150"
        ]
    );
    assert!(findings[..3].iter().all(|d| d.severity != Severity::Error));
    let w150 = &findings[3];
    assert_eq!(w150.severity, Severity::Warning);
    assert!(w150.message.contains("'@acme/squat'"), "{}", w150.message);
    assert!(w150.message.contains("pass 'audit'"), "{}", w150.message);
    assert!(w150.message.contains("'E001'"), "{}", w150.message);
    assert!(
        w150.message.contains("catalog does not list"),
        "{}",
        w150.message
    );
}

#[specforge_test(requirement = "FEATURE-013")]
fn previous_is_the_baseline_of_the_declared_kinds() {
    let spec = "verification V \"V\" {\n  phase 03\n}\n\ndecision D \"D\" {\n  phase 03\n  origin context\n}\n";
    let head = format!("{}{spec}", crate::computed::BASE);
    let project = crate::computed::project(spec);
    let sha = "9f8e7d6000000000000000000000000000000000";
    let fake: specforge_effects::SharedGit = Arc::new(specforge_effects::testing::FakeGit::repo(
        project.root(),
        sha,
        vec![("a.spec".into(), head.into_bytes())],
    ));
    let runtime = Arc::new(specforge_project::testing::gsd_history_runtime(
        json!([{"entity": "v1.0/03/V", "field": "status", "value": "passed"}]),
    ));
    project.compile_with(runtime.clone(), Some(fake));
    let input = last_input(&runtime, "__pass_verify_status");
    let previous = &input["previous"];
    assert_eq!(previous["revision"], sha);
    let ids: Vec<&String> = previous["entities"].as_object().unwrap().keys().collect();
    assert_eq!(ids, ["v1.0/03/V"], "only the kinds the pass names");
    let fields = &previous["entities"]["v1.0/03/V"]["fields"];
    assert_eq!(fields["phase"], "v1.0/03");
    assert_eq!(fields["status"], "passed", "computed values are included");
}

/// A pass finding of a code the extension catalogs `machine` is marked machine where it enters the host
/// (ADR 0337 D7); its other findings are the project's.
#[test]
fn a_pass_finding_of_a_machine_code_is_marked_machine() {
    let output = PassOutput {
        diagnostics: vec![
            PassDiagnostic::new("W951", PassSeverity::Warning, "unreachable"),
            PassDiagnostic::new("W950", PassSeverity::Warning, "plain"),
        ],
        summary: Default::default(),
        values: Vec::new(),
    };
    let code = |local: &str, machine| specforge_diagnostics::ExtensionCode {
        local: local.to_string(),
        title: "t".to_string(),
        explanation: "e".to_string(),
        docs: None,
        machine,
        reported_while: None,
        settled_later: false,
        facts: Vec::new(),
    };
    let mut book = specforge_diagnostics::Codebook::default();
    book.add("@acme/links", vec![code("W950", false), code("W951", true)])
        .unwrap();
    let findings = specforge_project::passes::pass_findings(
        "@acme/links",
        "links",
        specforge_wasm::Passed::from(output),
        &specforge_registry::EntitySnapshot::default(),
        None,
        &book,
    );
    let marked: Vec<_> = findings
        .iter()
        .map(|d| (d.code.as_str(), d.machine))
        .collect();
    assert_eq!(
        marked,
        [("acme.links/W950", false), ("acme.links/W951", true)]
    );
}
