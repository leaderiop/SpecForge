//! A value is written in its field's one form (ADR 0147): `check` warns W159 and `format` rewrites it.

use crate::support::{Cli, TestProject};
use specforge_ops::testing::specs;

/// A gsd project with `source` at `file`.
fn project(file: &str, source: &str) -> TestProject {
    TestProject::new()
        .enabling(&specs::GSD)
        .config(|c| c["spec_root"] = "spec".into())
        .file(file, source)
}

/// A requirement whose `tier`, a word, is written as text.
const CART: &str =
    "requirement ADD-01 \"Add\" {\n  tier     \"v2\"\n  text     \"x\"\n  category \"Cart\"\n}\n";

#[specforge_test_macros::test(requirement = "FEATURE-018")]
fn check_reports_a_tag_written_as_text() {
    let dir = project("spec/cart.spec", CART);

    let diagnostics = Cli::on(&dir).document(&["check"]).json;

    let w159: Vec<_> = diagnostics
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == "W159")
        .collect();
    assert_eq!(w159.len(), 1, "{diagnostics}");
    assert_eq!(w159[0]["span"]["start_line"], 2, "{diagnostics}");
    let message = w159[0]["message"].as_str().unwrap();
    assert!(
        message.contains("'tier' of requirement 'ADD-01'") && message.contains("v2"),
        "{message}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn format_writes_a_tag_bare() {
    let dir = project("spec/cart.spec", CART);
    let cli = Cli::on(&dir);
    let before = cli.run(&["export", "--format", "json"]).exits(0).stdout;

    cli.run(&["format", "--check"]).exits(1);
    cli.run(&["format"]).exits(0);

    let written = std::fs::read_to_string(dir.root().join("spec/cart.spec")).unwrap();
    assert!(written.contains("\n  tier     v2\n"), "{written}");
    let after = cli.run(&["export", "--format", "json"]).exits(0).stdout;
    assert_eq!(before, after, "formatting the quotes keeps the graph");
}

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn format_quotes_text_written_bare() {
    let dir = project(
        "spec/cart.spec",
        "requirement ADD-01 \"Add\" {\n  text     \"x\"\n  category Cart\n  tier     v2\n}\n",
    );

    Cli::on(&dir).run(&["format"]).exits(0);

    let written = std::fs::read_to_string(dir.root().join("spec/cart.spec")).unwrap();
    assert!(written.contains("\n  category \"Cart\"\n"), "{written}");
}

const DEFAULTS: &str = "defaults requirement {\n  tier \"v2\"\n}\n\n\
                        requirement ADD-01 \"Add\" {\n  text     \"x\"\n  category \"Cart\"\n}\n\n\
                        requirement REMOVE-01 \"Remove\" {\n  text     \"y\"\n  category \"Cart\"\n}\n";

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn format_writes_a_defaults_blocks_values_in_the_forms_of_the_kind_it_names() {
    let dir = project("spec/cart.spec", DEFAULTS);
    let cli = Cli::on(&dir);
    let before = cli.run(&["export", "--format", "json"]).exits(0).stdout;

    cli.run(&["format", "--check"]).exits(1);
    cli.run(&["format"]).exits(0);

    let written = std::fs::read_to_string(dir.root().join("spec/cart.spec")).unwrap();
    assert!(
        written.starts_with("defaults requirement {\n  tier v2\n}\n"),
        "{written}"
    );
    let after = cli.run(&["export", "--format", "json"]).exits(0).stdout;
    assert_eq!(
        before, after,
        "formatting a default's quotes keeps the graph"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-018")]
fn check_reports_a_defaults_value_in_the_other_form_once_at_the_default() {
    let dir = project("spec/cart.spec", DEFAULTS);
    let diagnostics = Cli::on(&dir).document(&["check"]).json;
    let w159: Vec<_> = diagnostics
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == "W159")
        .collect();
    assert_eq!(w159.len(), 1, "{diagnostics}");
    assert_eq!(w159[0]["span"]["start_line"], 2, "{diagnostics}");
    let message = w159[0]["message"].as_str().unwrap();
    assert!(
        message.contains("of defaults requirement") && !message.contains("ADD-01"),
        "{message}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn check_format_and_set_agree_on_a_quoted_number_a_quoted_date_and_a_whole_value_on_a_list() {
    let dir = project(
        "spec/g.spec",
        "milestone v1 \"V1\" {\n}\n\n\
         phase 01 \"P\" {\n  milestone        v1\n  slug             \"p\"\n  goal             \"g\"\n  \
         success_criteria [\"It works\", \"It is checked\"]\n}\n\n\
         validation val \"V\" {\n  phase         01\n  max_latency_s \"30\"\n}\n\n\
         context c1 \"C\" {\n  phase      01\n  boundary   \"b\"\n  gathered   \"2026-03-01\"\n  \
         discretion \"naming\"\n}\n",
    );
    let cli = Cli::on(&dir);
    let w159 = cli
        .document(&["check"])
        .json
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == "W159")
        .count();
    assert_eq!(w159, 3);
    let before = cli.run(&["export", "--format", "json"]).exits(0).stdout;

    cli.run(&["format", "--check"]).exits(1);
    cli.run(&["format"]).exits(0);

    let written = std::fs::read_to_string(dir.root().join("spec/g.spec")).unwrap();
    for line in [
        "\n  max_latency_s 30\n",
        "\n  discretion [\"naming\"]\n",
        "\n  gathered   2026-03-01\n",
    ] {
        assert!(written.contains(line), "{line:?} in {written}");
    }
    let after = cli.run(&["export", "--format", "json"]).exits(0).stdout;
    assert_eq!(before, after);
    for args in [
        &["set", "val", "max_latency_s", "30", "--dry-run"][..],
        &["set", "c1", "discretion", "naming", "--dry-run"][..],
        &["set", "c1", "gathered", "2026-03-01", "--dry-run"][..],
    ] {
        let run = cli.run(args).exits(0);
        assert!(
            run.stdout.contains("nothing to write"),
            "{args:?}: {}",
            run.stdout
        );
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-018")]
fn a_date_field_holds_one_calendar_day_written_bare() {
    let day = |id: &str, defined: &str| {
        format!(
            "requirement {id} \"D\" {{\n  text \"x\"\n  category \"c\"\n  tier v2\n  defined {defined}\n}}\n\n"
        )
    };
    let dir = project(
        "spec/d.spec",
        &[
            ("D-01", "2026-03-01"),
            ("D-02", "\"2026-03-02\""),
            ("D-03", "2026-02-30"),
            ("D-04", "\"March 2026\""),
            ("D-05", "\"Q3 2026\""),
            ("D-06", "2026-13-01"),
        ]
        .map(|(id, defined)| day(id, defined))
        .concat(),
    );
    let cli = Cli::on(&dir);
    let diagnostics = cli.document(&["check"]).json;
    let codes = |code: &str| -> Vec<String> {
        diagnostics
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["code"] == code)
            .map(|d| d["message"].as_str().unwrap().to_string())
            .collect()
    };
    let e061 = codes("E061");
    assert_eq!(e061.len(), 4, "{e061:?}");
    for (needle, given) in [
        ("'D-03'", "was given 2026-02-30"),
        ("'D-04'", "was given \"March 2026\""),
        ("'D-05'", "\"Q3 2026\""),
        ("'D-06'", "2026-13-01"),
    ] {
        assert!(
            e061.iter().any(|m| m.contains(needle) && m.contains(given)),
            "{needle}: {e061:?}"
        );
    }
    for retired in ["I053", "I086", "I087"] {
        assert!(codes(retired).is_empty(), "{retired}");
    }
    let schema = cli
        .run(&["schema", "--kind", "requirement"])
        .exits(0)
        .stdout;
    assert!(schema.contains("\"field_type\": \"date\""), "{schema}");
    let ok = cli
        .run(&["set", "D-01", "defined", "2026-03-01", "--dry-run"])
        .exits(0);
    assert!(ok.stdout.contains("nothing to write"), "{}", ok.stdout);
    let before = std::fs::read_to_string(dir.root().join("spec/d.spec")).unwrap();
    let bad = cli.run(&["set", "D-01", "defined", "2026-02-31"]);
    assert_ne!(bad.code, 0);
    assert!(
        bad.stderr.contains("E080") && bad.stderr.contains("E061"),
        "{}",
        bad.stderr
    );
    assert_eq!(
        before,
        std::fs::read_to_string(dir.root().join("spec/d.spec")).unwrap()
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-131")]
fn new_names_a_date_fields_value_as_a_calendar_day() {
    let dir = project("spec/g.spec", "");
    let help = Cli::on(&dir)
        .run(&["new", "requirement", "--help"])
        .exits(0);
    assert!(
        help.stdout.contains("--defined <YYYY-MM-DD>"),
        "{}",
        help.stdout
    );
}

/// `new` takes a list of text as `set` takes it: one value is one item, commas and all, and the flag repeated gives
/// several; a reference list also splits one value at its commas. Its help says so.
#[specforge_test_macros::test(requirement = "FEATURE-131")]
fn new_takes_a_list_fields_items_as_set_does() {
    let dir = project("spec/g.spec", "");
    let cli = Cli::on(&dir);
    let new = |id: &str, flags: &[&str]| {
        let mut args = vec!["new", "milestone", id, "Choice", "--in", "spec/g.spec"];
        args.extend_from_slice(flags);
        cli.run(&args).exits(0);
    };
    new("by_new_one", &["--target_features", "a,b"]);
    new(
        "by_new_two",
        &["--target_features", "a", "--target_features", "b"],
    );
    new("by_set_one", &[]);
    new("by_set_two", &[]);
    cli.run(&["set", "by_set_one", "target_features", "a,b"])
        .exits(0);
    cli.run(&["set", "by_set_two", "target_features", "a", "b"])
        .exits(0);
    let text = std::fs::read_to_string(dir.root().join("spec/g.spec")).unwrap();
    let tags = |id: &str| -> String {
        let start = text.find(&format!("milestone {id} ")).expect("the block");
        text[start..]
            .lines()
            .find(|line| line.trim_start().starts_with("target_features"))
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
    };
    assert_eq!(tags("by_new_one"), "target_features [\"a,b\"]", "{text}");
    assert_eq!(tags("by_new_one"), tags("by_set_one"), "{text}");
    assert_eq!(
        tags("by_new_two"),
        "target_features [\"a\", \"b\"]",
        "{text}"
    );
    assert_eq!(tags("by_new_two"), tags("by_set_two"), "{text}");

    // A phase has a list of text (`success_criteria`) and a reference list (`requirements`).
    let help = cli.run(&["new", "phase", "--help"]).exits(0).stdout;
    assert!(
        help.contains("repeat the flag for several items; each value is one item, commas and all"),
        "{help}"
    );
    assert!(
        help.contains("repeat the flag for several items, or separate them with commas"),
        "{help}"
    );
}

/// Format keeps a padded value, check reports it before and after, and a typed edit of the block works.
#[specforge_test_macros::test(requirement = "FEATURE-009")]
fn format_keeps_a_padded_value_and_check_reports_it_after_as_before() {
    let text = "workstream ws_one \"W\" {\n  purpose \"p\"\n}\n\nmilestone m1 \"M\" {\n  workstream \" ws_one \"\n}\n\n\
                requirement R-01 \"R\" {\n  text     \"x\"\n  category \"c\"\n  tier     \" v2\"\n}\n";
    let dir = project("spec/hello.spec", text);
    let cli = Cli::on(&dir);
    let codes = |cli: &Cli| -> Vec<String> {
        cli.document(&["check"])
            .json
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["code"].as_str().unwrap().to_string())
            .collect()
    };
    let (codes_before, export_before) = (
        codes(&cli),
        cli.run(&["export", "--format", "json"]).exits(0).stdout,
    );
    assert!(codes_before.iter().any(|c| c == "E003"), "{codes_before:?}");
    assert!(codes_before.iter().any(|c| c == "E061"), "{codes_before:?}");

    cli.run(&["format", "--check"]).exits(0);
    cli.run(&["format"]).exits(0);

    let written = std::fs::read_to_string(dir.root().join("spec/hello.spec")).unwrap();
    assert_eq!(written, text);
    assert_eq!(
        cli.run(&["export", "--format", "json"]).exits(0).stdout,
        export_before
    );
    assert_eq!(codes(&cli), codes_before);
    cli.run(&["set", "R-01", "text", "new", "--dry-run"])
        .exits(0);
}
