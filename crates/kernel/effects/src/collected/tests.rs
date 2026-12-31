use specforge_protocol_types::{CollectorDescriptor, ProcessConfig};

use super::*;
use crate::scope::rules;

fn collector(json: serde_json::Value) -> CollectorDescriptor {
    let mut whole = serde_json::json!({"name": "r", "input_formats": [], "export": "collect__r", "capability": "run"});
    whole
        .as_object_mut()
        .unwrap()
        .extend(json.as_object().unwrap().clone());
    serde_json::from_value(whole).unwrap()
}

fn process(argv: &[&str], template: Option<&str>) -> ProcessScope {
    ProcessScope {
        argv: argv.iter().map(ToString::to_string).collect(),
        config: template.map(|template| ProcessConfig {
            name: "a.toml".into(),
            template: template.into(),
        }),
        ..ProcessScope::default()
    }
}

/// Each file is where the collector's declaration puts it, and the one a person reads is the one the run is given.
#[test]
fn a_run_s_files_are_named_by_what_the_collector_declares() {
    let scope = process(&["t", "{config}"], Some("x"));
    let of = |json| CollectorRun::of(&collector(json), Some(&scope)).unwrap();
    let run = of(serde_json::json!({"capture": "stdout"}));
    assert_eq!(run.report, ".specforge/reports/r.json");
    assert_eq!(run.config.as_deref(), Some(".specforge/reports/r.a.toml"));
    assert_eq!(
        run.capture.as_deref(),
        Some(".specforge/reports/r.json.stdout.txt")
    );
    // A report with no extension is a directory: the output is kept in it.
    let run = of(serde_json::json!({"capture": "stdout", "report": "out/r/"}));
    assert_eq!(run.capture.as_deref(), Some("out/r/r.stdout.txt"));
    // An unknown capture keeps nothing (E058 when it runs).
    assert_eq!(of(serde_json::json!({"capture": "stderr"})).capture, None);
    // No command and no report: it reads through its ports.
    let mut ports = collector(serde_json::json!({}));
    ports.capability = None;
    assert_eq!(CollectorRun::of(&ports, None), None);
}

#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn the_line_a_person_approves_names_each_file_and_says_what_is_replaced() {
    let run = |json| CollectorRun::of(&collector(json), None).unwrap();
    let told = process(&["t", "--out={report}"], None);
    let line = |scope: &ProcessScope, runs: &[CollectorRun]| {
        let line = rules(&PortScope::Process(scope.clone())).summary(runs);
        line.split_once("less credentials, ").unwrap().1.to_string()
    };
    assert_eq!(
        line(
            &told,
            &[run(
                serde_json::json!({"report": "r.txt", "capture": "stdout"})
            )]
        ),
        "reports to r.txt, which it reads as {report}; a file there is replaced, its output is kept in \
         r.txt.stdout.txt; a file there is replaced"
    );
    let glob = process(&["t"], None);
    assert!(
        line(&glob, &[run(serde_json::json!({"report": "**/r.json"}))])
            .ends_with("its report is read from \"**/r.json\"")
            || line(&glob, &[run(serde_json::json!({"report": "**/r.json"}))])
                .ends_with("its report is read from **/r.json")
    );
    // Two collectors of one capability: each line says whose it is.
    let two = [
        run(serde_json::json!({"name": "a", "report": "a.txt"})),
        run(serde_json::json!({"name": "b", "report": "b.txt"})),
    ];
    assert_eq!(
        line(&told, &two),
        "for a: reports to a.txt, which it reads as {report}; a file there is replaced, for b: reports to b.txt, which \
         it reads as {report}; a file there is replaced"
    );
}

/// A name or a report that a shell, a path or a config file reads as more than letters is refused, whichever file it is
/// in; every name and report this repository's extensions declare is plain.
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn a_name_or_a_report_that_is_not_plain_is_refused() {
    for c in (0u32..0x180).filter_map(char::from_u32) {
        let plain = c.is_ascii_alphanumeric() || "._-".contains(c);
        let named = collector(serde_json::json!({"name": format!("r{c}x")}));
        assert_eq!(collector_refusal(&named).is_none(), plain, "{c:?}");
        let reports = collector(serde_json::json!({"report": format!("r{c}x.txt")}));
        assert_eq!(
            collector_refusal(&reports).is_none(),
            plain || "/*?".contains(c),
            "{c:?}"
        );
    }
    for empty in [
        serde_json::json!({"name": ""}),
        serde_json::json!({"report": ""}),
    ] {
        assert!(collector_refusal(&collector(empty)).is_some());
    }
    for report in [".specforge/reports/rust-test.xml", "**/rust-sbom.cdx.json"] {
        assert_eq!(
            collector_refusal(&collector(serde_json::json!({"report": report}))),
            None
        );
    }
}

/// An approval holds the files the command is told: another report, or a kept output where there was none, asks again
/// (D-36(1)), and an approval of an older store, which names none, covers nothing.
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn an_approval_of_one_report_is_none_of_another() {
    use crate::testing::MemoryConsent;
    use crate::{Approval, Consent as _, EffectsCeiling, Grant, Provenance, Roots};
    let consent = MemoryConsent::default();
    let approved = |json| {
        let mut declaration = ExtensionDeclaration {
            capabilities: serde_json::from_value(serde_json::json!([
                {"name": "run", "why": "run it", "call_kinds": ["collect"], "port": "process", "argv": ["t", "{report}"]},
            ]))
            .unwrap(),
            collectors: vec![collector(json)],
            ..ExtensionDeclaration::default()
        };
        declaration.handshake.name = "@acme/x".into();
        let grant = Grant::decide(
            &declaration,
            &Provenance::third_party(b"blob"),
            &EffectsCeiling::default(),
            &Roots::new("/p", "/p/spec"),
            &consent,
        );
        let granted = &grant.capabilities()[0];
        (granted.approved, grant.key(granted).unwrap())
    };
    let first = serde_json::json!({"report": "r.txt"});
    let (before, key) = approved(first.clone());
    assert!(!before);
    let mut old = key.clone();
    old.runs.clear();
    consent.approve(Approval::Capability(old)).unwrap();
    assert!(!approved(first.clone()).0);
    consent.approve(Approval::Capability(key)).unwrap();
    assert!(approved(first).0);
    assert!(!approved(serde_json::json!({"report": "other.txt"})).0);
    assert!(!approved(serde_json::json!({"report": "r.txt", "capture": "stdout"})).0);
}
