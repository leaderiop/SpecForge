//! A diagnostic spanned in `specforge.json` (W019, W166, E087, ...) rendered by `check` with its snippet and help,
//! never a fetch failure; the snippet never repeats a committed secret's value, and the masked value keeps every
//! later span on its own line.

use crate::support::{Cli, TestProject};

/// The `check` of a project with `config` as its specforge.json, stdout and stderr together.
fn check(config: &str) -> String {
    let project = TestProject::new().raw_config(config).file(
        "spec/hello.spec",
        "spec \"hello\" {\n  version \"0.1.0\"\n}\n",
    );
    let run = Cli::on(&project).run(&["check"]);
    format!("{}{}", run.stdout, run.stderr)
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn check_shows_manifest_warnings_with_their_snippet_and_help() {
    let out = check(
        r#"{
  "extensions": ["@specforge/checks", "@gsd/core"],
  "name": "w019",
  "spec_root": "spec",
  "version": "0.1.0",
  "checks": {"fields": {"spec.version": ["nope"]}},
  "settings": {
    "@acme/x": { "region": "eu-west-9" }
  }
}"#,
    );
    assert!(!out.contains("Unable to fetch source"), "{out}");
    assert!(out.contains("specforge.json:6:25"), "{out}");
    assert!(out.contains("specforge.json:8:5"), "{out}");
    assert!(
        out.contains(r#""checks": {"fields": {"spec.version": ["nope"]}},"#),
        "{out}"
    );
    assert!(out.contains(r#"add "@acme/x" to "extensions""#), "{out}");
    // An extension the project does not load has no declared secrets: every value under it is masked.
    assert!(out.contains(r#""region""#), "{out}");
    assert!(!out.contains("eu-west-9"), "{out}");
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_committed_secret_is_never_shown_by_a_snippet() {
    let out = check(
        r#"{
  "extensions": ["@specforge/checks", "@gsd/core"],
  "name": "e087",
  "spec_root": "spec",
  "version": "0.1.0",
  "settings": {
    "@specforge/checks": { "api_key": "sk-live-0123456789" }
  }
}"#,
    );
    assert!(out.contains("E087"), "{out}");
    assert!(out.contains("specforge.json:7:28"), "{out}");
    let line = out
        .lines()
        .find(|l| l.contains(r#""api_key": "#))
        .unwrap_or_else(|| panic!("no snippet line of api_key: {out}"));
    let value = line.split(r#""api_key": "#).nth(1).unwrap_or_default();
    let value = value.trim_end_matches(['}', ' ']);
    assert!(
        !value.is_empty() && value.chars().all(|c| c == '*'),
        "{line}"
    );
    assert!(!out.contains("sk-live-0123456789"), "{out}");
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_multi_line_secret_keeps_every_later_span_on_its_line() {
    let out = check(
        r#"{
  "extensions": ["@specforge/checks", "@gsd/core"],
  "name": "w019",
  "spec_root": "spec",
  "version": "0.1.0",
  "settings": {
    "@specforge/checks": { "api_token": [
      "sk-one",
      "sk-two"
    ] }
  },
  "checks": {"fields": {"spec.version": ["nope"]}}
}"#,
    );
    assert!(out.contains("E087"), "{out}");
    assert!(!out.contains("sk-one") && !out.contains("sk-two"), "{out}");
    assert!(out.contains("specforge.json:12:25"), "{out}");
    assert!(
        out.contains(r#""checks": {"fields": {"spec.version": ["nope"]}}"#),
        "{out}"
    );
}
