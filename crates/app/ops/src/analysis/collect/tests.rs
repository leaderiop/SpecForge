use super::collector::{command_line, expanded_config, report_path, root_as_code, wildcard};
use super::*;
use crate::Containment;
use crate::testing::Viewed;
use specforge_common::Severity;
use specforge_common::remedy::Declared;
use specforge_effects::CollectorRun;
use specforge_protocol_types::{CollectEntityResult, CollectOutput, TestResult, TestStatus};
use specforge_test_macros::test as specforge_test;

fn words(words: &[&str]) -> Declared<Vec<String>> {
    Declared::new(words.iter().map(ToString::to_string).collect())
}

fn collector(report: &str) -> Collector {
    Collector {
        extension: "@acme/runner".into(),
        name: "acme".into(),
        export: "collect__acme".into(),
        detect: vec!["acme.config.*".into()],
        detect_repository: false,
        run: words(&["acme", "--out={report}"]),
        files: Some(CollectorRun {
            collector: "acme".into(),
            report: report.into(),
            config: None,
            capture: None,
        }),
        refused: None,
        capture: None,
        writes: false,
        inputs: Vec::new(),
        capability: None,
        answers: Vec::new(),
        config: None,
        filter: words(&[]),
        install: None,
        requires: Vec::new(),
    }
}

#[specforge_test(requirement = "FEATURE-128")]
fn wildcard_matches_segments() {
    assert!(wildcard("vitest.config.*", "vitest.config.ts"));
    assert!(wildcard("*.json", "a.json"));
    assert!(wildcard("a*b*c", "a-b-c"));
    assert!(!wildcard("vitest.config.*", "vite.config.ts"));
    assert!(!wildcard("a*a", "a"));
}

#[specforge_test(requirement = "FEATURE-128")]
fn a_repository_the_git_port_locates_selects_a_collector_detecting_one() {
    use specforge_effects::git::Located;
    use specforge_effects::testing::FakeGit;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo/sub/project");
    std::fs::create_dir_all(&root).unwrap();
    let repository = Collector {
        detect: Vec::new(),
        detect_repository: true,
        ..collector("r.json")
    };
    let collectors = [repository];
    // the port decides, never a `.git` on disk: here a directory two levels up that the port does not locate
    std::fs::create_dir(dir.path().join("repo/.git")).unwrap();
    assert!(detect(&collectors, &root, Some(&FakeGit::none())).is_empty());
    assert!(detect(&collectors, &root, None).is_empty(), "no port");
    let found = FakeGit::repo(&dir.path().join("repo"), "abc", Vec::new());
    assert_eq!(detect(&collectors, &root, Some(&found)).len(), 1);
    // one the port refuses to read is still one: the collector's own locate says why
    let mut refused = FakeGit::none();
    refused.located = Located::Unavailable("GIT_DIR names another repository".into());
    assert_eq!(detect(&collectors, &root, Some(&refused)).len(), 1);
    // files alone, as before
    assert!(detect(&[collector("r.json")], &root, Some(&found)).is_empty());
}

#[specforge_test(requirement = "FEATURE-128")]
fn report_path_must_stay_inside_the_project() {
    let root = Path::new("/p");
    let any = Containment::unbounded();
    assert_eq!(
        report_path(&collector("out/r.json"), root, &any)
            .unwrap()
            .at,
        Path::new("/p/out/r.json")
    );
    assert!(report_path(&collector("../r.json"), root, &any).is_err());
    assert!(report_path(&collector("/etc/r.json"), root, &any).is_err());
}

fn collected(entries: &[(&str, &str, TestStatus)]) -> CollectOutput {
    let mut by_entity: BTreeMap<&str, Vec<TestResult>> = BTreeMap::new();
    for (id, name, status) in entries {
        by_entity.entry(id).or_default().push(TestResult {
            name: name.to_string(),
            status: *status,
            verify: None,
            duration_ms: None,
        });
    }
    CollectOutput {
        entity_results: by_entity
            .into_iter()
            .map(|(id, tests)| CollectEntityResult {
                entity_id: id.to_string(),
                test_results: tests,
            })
            .collect(),
        unlinked: Vec::new(),
        plan: None,
        facts: Vec::new(),
        warnings: Vec::new(),
    }
}

#[specforge_test(requirement = "FEATURE-128")]
fn known_entities_are_the_snapshots_records() {
    use specforge_common::{SourceSpan, Sym};
    use specforge_parser::{EntityId, EntityKind, FieldMap, VerifyStatement};

    let mut graph = specforge_graph::Graph::new();
    let fields = FieldMap::new();
    graph.add_node(specforge_graph::Node {
        id: EntityId {
            raw: Sym::new("widget"),
        },
        kind: EntityKind {
            raw: Sym::new("behavior"),
        },
        title: None,
        fields,
        source_span: SourceSpan {
            file: Sym::new("t.spec"),
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1,
        },
        methods: Vec::new(),
        obligations: vec![
            VerifyStatement {
                kind: "unit".into(),
                description: "first".into(),
            },
            VerifyStatement {
                kind: "integration".into(),
                description: "second".into(),
            },
        ],
        scope: None,
        unheld: Vec::new(),
        located: Vec::new(),
        dangling: Vec::new(),
        verdicts: Vec::new(),
    });
    let fixture = specforge_project::testing::Assembled::new().graph(graph);
    let view = fixture.view();

    let known = KnownEntities::of(view.entities());

    assert!(known.contains("widget"));
    assert!(!known.contains("gadget"));
    assert_eq!(known.obligations("widget"), ["first", "second"]);
}

#[specforge_test(requirement = "FEATURE-128")]
fn merge_replaces_only_the_same_runner() {
    let known = KnownEntities::from_iter(["a", "b"].map(|s| (s.to_string(), Vec::new())));
    let mut report = TestReport {
        runner: None,
        results: BTreeMap::new(),
    };
    merge(
        &mut report,
        "vitest",
        &collected(&[("a", "t1", TestStatus::Passed)]),
        &known,
    );
    let (stats, diags) = merge(
        &mut report,
        "cargo-test",
        &collected(&[
            ("a", "t2", TestStatus::Failed),
            ("b", "t3", TestStatus::Skipped),
            ("zz", "t4", TestStatus::Passed),
        ]),
        &known,
    );
    assert_eq!(
        stats,
        MergeStats {
            entities: 1,
            passed: 0,
            failed: 1,
            skipped: 1,
            by_convention: 0
        }
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "W115");
    assert_eq!(report.results["a"].tests.len(), 2);
    assert!(!report.results.contains_key("b"));
    assert_eq!(report.runner.as_deref(), Some("cargo-test, vitest"));

    // Re-collecting cargo-test drops its old results, keeps vitest's.
    merge(&mut report, "cargo-test", &collected(&[]), &known);
    assert_eq!(report.results["a"].tests.len(), 1);
    assert_eq!(
        report.results["a"].tests[0].result.status,
        TestStatus::Passed
    );
    assert_eq!(report.runner.as_deref(), Some("vitest"));
}

fn empty_report() -> TestReport {
    TestReport {
        runner: None,
        results: BTreeMap::new(),
    }
}

#[specforge_test(requirement = "FEATURE-128")]
fn the_report_collect_writes() {
    let known = KnownEntities::from_iter([("a".to_string(), Vec::new())]);
    let mut report = empty_report();
    merge(
        &mut report,
        "vitest",
        &collected(&[("a", "t1", TestStatus::Passed)]),
        &known,
    );
    assert_eq!(
        serde_json::to_value(&report).unwrap()["results"]["a"],
        serde_json::json!({"tests": [
            {"name": "t1", "status": "passed", "runner": "vitest"}
        ]})
    );
}

#[specforge_test(requirement = "INVARIANT-005")]
fn unknown_entities_are_dropped_with_w115() {
    let known = KnownEntities::from_iter([("a".to_string(), Vec::new())]);
    let mut report = empty_report();
    let (_, diags) = merge(
        &mut report,
        "r",
        &collected(&[("zz", "t", TestStatus::Passed)]),
        &known,
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "W115");
    assert_eq!(diags[0].severity, Severity::Warning);
    assert!(report.results.is_empty());
}

#[specforge_test(requirement = "INVARIANT-005")]
fn skipped_tests_are_not_recorded() {
    let known = KnownEntities::from_iter([("a".to_string(), Vec::new())]);
    let mut report = empty_report();
    let (stats, _) = merge(
        &mut report,
        "r",
        &collected(&[("a", "t", TestStatus::Skipped)]),
        &known,
    );
    assert_eq!(stats.skipped, 1);
    assert!(!report.results.contains_key("a"));
}

#[test]
fn collect_without_a_root_is_no_project() {
    let fixture = specforge_project::testing::Assembled::new();

    let error = collect(
        &fixture.rootless_view(),
        Request {
            runner: None,
            mode: Mode::NoRun,
            announce: &mut |_, _| {},
            filter: None,
            caller: crate::testing::caller(),
        },
        &crate::testing::ScriptedMachine::new(),
        &specforge_effects::testing::MemoryConsent::default(),
    )
    .unwrap_err();

    assert_eq!(error.error.code, "no_project");
    assert!(
        !fixture.root().join("specforge-report.json").exists(),
        "nothing is written"
    );
}

#[specforge_test(requirement = "INVARIANT-067")]
fn an_unknown_runner_is_invalid_input_about_it() {
    let dir = tempfile::tempdir().unwrap();
    let available = vec![collector("r.json")];

    let refusal = select(&available, Some("nope"), dir.path(), None, false).unwrap_err();
    assert_eq!(refusal.error.kind, OpErrorKind::InvalidInput);
    assert_eq!(refusal.error.code, "E058");
    assert_eq!(refusal.subject, Some(CollectField::Runner));
    // The collector's own name and its extension's both answer.
    assert!(select(&available, Some("acme"), dir.path(), None, false).is_ok());
    assert!(select(&available, Some("@acme/runner"), dir.path(), None, false).is_ok());

    // No collector at all, or none detected: a refusal of the project.
    let refusal = select(&[], Some("nope"), dir.path(), None, false).unwrap_err();
    assert_eq!(refusal.error.kind, OpErrorKind::PreconditionFailed);
    assert_eq!(refusal.subject, None);
    let several = [collector("a.json"), collector("b.json")];
    let refusal = select(&several, None, dir.path(), None, false);
    assert_eq!(refusal.unwrap_err().subject, None);
}

#[cfg(unix)]
#[test]
fn a_bounded_collect_refuses_a_report_location_that_leaves_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("proj");
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("target")).unwrap();
    let within = Containment::within(&root);

    // A declared name is judged as text first, then where it lands.
    let error = report_path(&collector("target/r.json"), &root, &within).unwrap_err();
    assert_eq!(error.code, crate::OUTSIDE_ROOT);
    assert_eq!(error.kind, OpErrorKind::InvalidInput);
    // The report file itself, a link to a file outside.
    std::os::unix::fs::symlink(
        outside.join("victim.json"),
        root.join("specforge-report.json"),
    )
    .unwrap();
    assert!(within.resolve(&root.join("specforge-report.json")).is_err());
    // The CLI's containment follows both (ADR 0092 D6).
    let any = Containment::unbounded();
    assert!(report_path(&collector("target/r.json"), &root, &any).is_ok());
}

#[cfg(unix)]
#[test]
fn an_unbounded_collect_writes_the_report_where_its_link_points() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("elsewhere.json");
    let link = dir.path().join("specforge-report.json");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let held = Containment::unbounded().resolve(&link).unwrap();

    save_report(&held, &empty_report()).unwrap();

    // ADR 0092 D6: the CLI follows the user's link, and keeps it.
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert!(
        std::fs::read_to_string(&target)
            .unwrap()
            .contains("results")
    );
}

fn known(ids: &[&str]) -> KnownEntities {
    KnownEntities::from_iter(ids.iter().map(|s| (s.to_string(), Vec::new())))
}

#[specforge_test(requirement = "FEATURE-128")]
fn a_short_id_is_filed_under_its_full_path() {
    let known = known(&["v1.0/03/TR1"]);
    let mut report = empty_report();
    let (stats, diags) = merge(
        &mut report,
        "vitest",
        &collected(&[("TR1", "t1", TestStatus::Passed)]),
        &known,
    );
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(stats.entities, 1);
    assert_eq!(report.results["v1.0/03/TR1"].tests.len(), 1);
    assert!(!report.results.contains_key("TR1"));
}

#[specforge_test(requirement = "FEATURE-128")]
fn a_rooted_id_is_filed_under_its_path() {
    let known = known(&["v1.0/03/TR1"]);
    let mut report = empty_report();
    let (_, diags) = merge(
        &mut report,
        "vitest",
        &collected(&[("/v1.0/03/TR1", "t1", TestStatus::Passed)]),
        &known,
    );
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(report.results["v1.0/03/TR1"].tests.len(), 1);
}

#[specforge_test(requirement = "FEATURE-128")]
fn an_ambiguous_short_id_stays_unknown() {
    let known = known(&["a/TR1", "b/TR1"]);
    let mut report = empty_report();
    let (stats, diags) = merge(
        &mut report,
        "vitest",
        &collected(&[("TR1", "t1", TestStatus::Passed)]),
        &known,
    );
    assert_eq!(stats.entities, 0);
    assert!(report.results.is_empty());
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "W115");
    assert!(
        diags[0].message.contains("unknown entity 'TR1'"),
        "{}",
        diags[0].message
    );
    assert!(
        diags[0]
            .message
            .contains("it names more than one entity: a/TR1, b/TR1"),
        "{}",
        diags[0].message
    );
}

#[specforge_test(requirement = "FEATURE-128")]
fn a_segment_suffix_only() {
    let known = known(&["v1.0/03/XTR1"]);
    let mut report = empty_report();
    let (_, diags) = merge(
        &mut report,
        "vitest",
        &collected(&[("TR1", "t1", TestStatus::Passed)]),
        &known,
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "W115");
    assert!(!diags[0].message.contains("more than one"));
    assert!(report.results.is_empty());
}

#[specforge_test(requirement = "FEATURE-128")]
fn two_spellings_of_one_entity_merge_once() {
    let known = known(&["v1.0/03/TR1"]);
    let mut report = empty_report();
    let (stats, _) = merge(
        &mut report,
        "vitest",
        &collected(&[
            ("TR1", "t", TestStatus::Passed),
            ("v1.0/03/TR1", "t", TestStatus::Passed),
        ]),
        &known,
    );
    assert_eq!(report.results["v1.0/03/TR1"].tests.len(), 1);
    assert_eq!((stats.entities, stats.passed), (1, 1));
}

#[specforge_test(requirement = "FEATURE-128")]
fn a_rooted_unknown_id_stays_unknown() {
    let known = known(&["v1.0/03/TR1"]);
    let mut report = empty_report();
    let (stats, diags) = merge(
        &mut report,
        "vitest",
        &collected(&[("/TR1", "t1", TestStatus::Passed)]),
        &known,
    );
    assert_eq!(stats.entities, 0);
    assert!(report.results.is_empty());
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "W115");
}

#[specforge_test(requirement = "FEATURE-128")]
fn the_config_expands_the_report_path_escaped_for_a_quoted_string() {
    let template = "[profile.specforge.junit]\npath = \"{report}\"\n";
    assert_eq!(
        expanded_config(template, Path::new("C:\\a \"b\"\\x\ty's.xml")),
        "[profile.specforge.junit]\npath = \"C:\\\\a \\\"b\\\"\\\\x\\u0009y's.xml\"\n"
    );
    let json = serde_json::json!({"path": "C:\\a \"b\"\\x\ty's.xml"}).to_string();
    let read: serde_json::Value = serde_json::from_str(&expanded_config(
        "{\"path\": \"{report}\"}",
        Path::new("C:\\a \"b\"\\x\ty's.xml"),
    ))
    .unwrap();
    assert_eq!(read.to_string(), json, "JSON reads the escape back");
}

#[test]
fn the_command_line_expands_the_config_placeholder() {
    let mut nextest = collector("out/r.xml");
    nextest.run = words(&[
        "cargo-nextest",
        "--tool-config-file",
        "specforge:{config}",
        "--out={report}",
    ]);
    assert_eq!(
        command_line(
            &nextest,
            Path::new("/p/out/r.xml"),
            Some(Path::new("/p/.specforge/reports/acme.nextest.toml")),
            None
        ),
        [
            "cargo-nextest",
            "--tool-config-file",
            "specforge:/p/.specforge/reports/acme.nextest.toml",
            "--out=/p/out/r.xml"
        ]
    );
}

#[test]
fn a_command_is_told_its_report_through_its_argv_or_its_config() {
    let mut told = collector("out/r.xml");
    assert!(told.told_its_report(), "--out={{report}} in its argv");
    told.run = words(&["cargo-nextest", "specforge:{config}"]);
    assert!(!told.told_its_report(), "{{config}} alone tells it nothing");
    told.config = Some(Declared::new(
        "[profile.specforge.junit]\npath = \"{report}\"\n".to_string(),
    ));
    assert!(told.told_its_report(), "{{report}} in its config");
    told.config = None;
    told.run = words(&["cargo", "test"]);
    assert!(
        !told.told_its_report(),
        "a command writing through SPECFORGE_REPORT"
    );
}

/// The project's own folder is no extension's text, and may be named anything: a command that puts it in a script is
/// refused only where a shell would read the name as code (D-36(1)).
#[test]
fn a_projects_path_is_refused_only_where_a_shell_reads_it_as_code() {
    let of = |argv: &[&str], config: Option<&str>, root: &str| {
        let mut collector = collector("r.txt");
        collector.run = words(argv);
        collector.config = config.map(|text| Declared::new(text.to_string()));
        root_as_code(&collector, std::path::Path::new(root))
    };
    let code = "/p/$(touch RAN)";
    let quote = "/p/Bob's app";
    // In a script: beside other words, or the whole of it.
    assert_eq!(of(&["sh", "-c", "cat > {report}"], None, code), Some('$'));
    assert_eq!(of(&["sh", "-c", "cat > {report}"], None, quote), Some('\''));
    for alone in [
        &["/bin/bash", "-ec", "{report}"][..],
        &["sh", "-c", "-e", "{report}"],
        &["sh", "-c", "--", "{report}"],
        &["bash", "-o", "pipefail", "-c", "{report}"],
        &["bash", "-ceo", "pipefail", "{report}"],
        &["su", "-c", "{report}", "me"],
        &["cmd.exe", "/C", "type", "{report}"],
        &["C:\\Program Files\\pwsh.exe", "-Command", "{report}"],
    ] {
        assert_eq!(of(alone, None, code), Some('$'), "{alone:?}");
    }
    assert_eq!(
        of(&["env", "sh", "-c", "{config}"], Some("x"), code),
        Some('$')
    );
    assert_eq!(
        of(&["sh", "{config}"], Some("echo {report}"), code),
        Some('$')
    );
    // An argument of its own, which no shell reads again.
    for root in [code, quote] {
        assert_eq!(of(&["acme", "--out={report}"], None, root), None, "{root}");
        assert_eq!(
            of(&["acme", "-c", "{config}"], Some("x"), root),
            None,
            "{root}"
        );
        for argument in [
            &["sh", "run.sh", "{report}"][..],
            &["sh", "-c", "cat > \"$1\"", "sh", "{report}"],
        ] {
            assert_eq!(of(argument, None, root), None, "{argument:?} {root}");
        }
    }
    // A name no shell reads as code runs anywhere, and so does a command told no path.
    assert_eq!(
        of(&["sh", "-c", "cat > {report}"], None, "/p/my app-1"),
        None
    );
    assert_eq!(of(&["sh", "-c", "echo x"], None, code), None);
}

/// RR22-10: `R&D` and `it's mine` are honest names. They are refused where a shell reads them, and only there.
#[test]
fn a_projects_name_is_refused_nowhere_but_where_a_shell_reads_it() {
    let of = |argv: &[&str], config: Option<&str>, root: &str| {
        let mut collector = collector("r.txt");
        collector.run = words(argv);
        collector.config = config.map(|text| Declared::new(text.to_string()));
        root_as_code(&collector, std::path::Path::new(root))
    };
    let (amp, apostrophe, code) = ("/p/R&D", "/p/it's mine", "/p/$(touch RAN)");
    // No shell in the command.
    for argv in [
        &["/usr/bin/env", "true", "trx;LogFileName={report}"][..],
        &["dotnet", "test", "--logger", "trx;LogFileName={report}"],
        &["acme", "-c", "write to {report}"],
        &["acme", "{config}", "a b {report}"],
    ] {
        for root in [amp, apostrophe, code] {
            assert_eq!(
                of(argv, Some("[a]\npath = \"{report}\""), root),
                None,
                "{argv:?} {root}"
            );
        }
    }
    let script = |text: &str, root: &str| of(&["sh", "-c", text], None, root);
    // The quotes that hold it, each for what it holds.
    for text in [
        "echo made > \"{report}\"",
        "# don't\necho made > \"{report}\"",
        "echo \\\" > \"{report}\"",
        "mkdir -p \"$(dirname \"{report}\")\"",
        "echo $'it\\'s' > \"{report}\"",
        "sh build.sh; cp out \"{report}\"",
        "cat <<< \"to {report}\"",
        "acme 2>&1 | tee \"{report}\"",
    ] {
        assert_eq!(script(text, amp), None, "{text}");
        assert_eq!(script(text, apostrophe), None, "{text}");
        assert_eq!(script(text, code), Some('$'), "{text}");
        assert_eq!(script(text, "/p/a\\b"), None, "{text}");
    }
    assert_eq!(script("acme > '{report}'", amp), None);
    assert_eq!(script("acme > '{report}'", code), None);
    assert_eq!(script("acme > '{report}'", apostrophe), Some('\''));
    // Quotes that do not hold it.
    for text in [
        "acme > {report}",
        "acme '' > {report}",
        "acme \"a\"{report}\"b\"",
        "echo \"$(basename {report})\"",
        "echo \"`basename {report}`\"",
        "sh -c \"cat '{report}'\"",
        "eval 2>&1 \"cat {report}\"",
        "trap 'rm \"{report}\"' EXIT",
        "echo \"{report}\" | sh",
        "cat <<< \"{report}\" | sh",
        "cat <<END\ndon't\nEND\nacme > {report} # '",
        "# don't\nacme > {report}",
        "echo \\' > {report}",
        "echo $'\\'' > {report}",
    ] {
        assert_eq!(script(text, amp), Some('&'), "{text}");
    }
    // A shell's script has options of its own.
    for argv in [
        &["sh", "run.sh", "-c", "{report}"][..],
        &["sh", "run.sh", "--command={report}"],
        &["bash", "-e", "run.sh", "-c{report}"],
    ] {
        assert_eq!(of(argv, None, amp), None, "{argv:?}");
    }
    // The other ways to give a shell its script.
    for argv in [
        &["fish", "-cacme > {report}"][..],
        &["su", "--command=acme > {report}", "me"],
        &["su", "me", "-c", "acme > {report}"],
        &["bash", "--rcfile", "x", "-c", "acme > {report}"],
        &["env", "-S", "sh -c 'acme > \"{report}\"'"],
    ] {
        assert_eq!(of(argv, None, amp), Some('&'), "{argv:?}");
    }
    assert_eq!(of(&["cmd", "/C", "acme > \"{report}\""], None, amp), None);
    assert_eq!(
        of(&["cmd", "/C", "acme > '{report}'"], None, amp),
        Some('&')
    );
    assert_eq!(
        of(&["pwsh", "-Command", "acme '{report}'"], None, amp),
        None
    );
    // A config file a shell reads, and one it only passes on.
    let bare = Some("acme > {report}");
    for argv in [
        &["sh", "{config}"][..],
        &["env", "bash", "-e", "{config}"],
        &["bash", "-o", "pipefail", "{config}"],
        &["bash", "--rcfile", "{config}", "-i"],
        &["bash", "--rcfile", "{config}", "-c", "acme"],
        &["env", "BASH_ENV={config}", "bash", "run.sh"],
        &["sh", "-c", ". \"{config}\""],
        &["sh", "-c", "cat \"{config}\" | sh"],
    ] {
        assert_eq!(of(argv, bare, amp), Some('&'), "{argv:?}");
        assert_eq!(of(argv, Some("acme > \"{report}\""), amp), None, "{argv:?}");
        assert_eq!(of(argv, Some("acme"), amp), None, "{argv:?}");
    }
    for argv in [
        &["sh", "-c", "acme --config \"$1\"", "sh", "{config}"][..],
        &["sh", "-c", "acme --config \"{config}\""],
        &["sh", "run.sh", "{config}"],
        &["sh", "run.sh", "ENV={config}"],
        &["acme", "{config}", "--", "sh", "run.sh"],
    ] {
        assert_eq!(of(argv, bare, amp), None, "{argv:?}");
    }
}
