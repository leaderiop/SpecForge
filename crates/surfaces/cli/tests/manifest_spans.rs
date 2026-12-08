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

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn an_extension_listed_but_not_loaded_has_every_setting_masked() {
    // `@acme/notinstalled` is enabled but not installed, so nothing declares which of its values is a secret.
    let out = check(
        r#"{
  "extensions": ["@gsd/core", "@acme/notinstalled"],
  "name": "a",
  "spec_root": "spec",
  "settings": { "@acme/notinstalled": { "pat": "LEAKME1" }, "@acme/x": { "a": "LEAKME2" } }
}"#,
    );
    assert!(out.contains("W166"), "{out}");
    assert!(out.contains(r#""pat": "#), "{out}");
    assert!(!out.contains("LEAKME1"), "{out}");
    assert!(!out.contains("LEAKME2"), "{out}");
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_credential_looking_key_outside_settings_is_masked() {
    // A provider's settings are passed on as written: its token is a secret like any other.
    let out = check(
        r#"{"extensions": ["@gsd/core"], "name": "d", "spec_root": "spec", "providers": [{"scheme": "gh", "alias": "github", "extension": "@acme/gh", "settings": {"api_token": "ghp_PROVIDERLEAK"}}], "settings": {"@acme/x": {"a": 1}}}"#,
    );
    assert!(out.contains("W166"), "{out}");
    assert!(out.contains(r#""api_token": "#), "{out}");
    assert!(!out.contains("ghp_PROVIDERLEAK"), "{out}");
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_non_ascii_line_keeps_the_column_and_the_underline() {
    // `€` is one character and three bytes: the location names the key's character column, and the underline
    // starts under the key.
    let out = check(
        r#"{
  "extensions": ["@gsd/core"],
  "name": "b",
  "spec_root": "spec",
  "settings": { "@acme/€": { "a": 1 }, "@acme/x": { "a": 2 } }
}"#,
    );
    assert!(out.contains("specforge.json:5:17"), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    let header = lines
        .iter()
        .position(|l| l.contains("specforge.json:5:40"))
        .unwrap_or_else(|| panic!("no report at 5:40: {out}"));
    let snippet = header
        + lines[header..]
            .iter()
            .position(|l| l.contains(r#""@acme/x""#))
            .unwrap_or_else(|| panic!("no snippet line: {out}"));
    let (snippet, underline) = (lines[snippet], lines[snippet + 1]);
    let column = |line: &str, at: usize| line[..at].chars().count();
    let key = column(snippet, snippet.find(r#""@acme/x""#).unwrap());
    let under = column(underline, underline.find('─').unwrap());
    assert_eq!(key, under, "{out}");
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_loaded_extensions_undeclared_key_is_masked_and_a_declared_setting_is_shown() {
    // Only a setting a loaded extension declares, and does not mark secret, is shown: a misspelt key, a key it does
    // not declare and a nested value under one are each masked, whatever their name looks like.
    let out = check(
        r#"{
  "extensions": ["@gsd/core"],
  "name": "a",
  "spec_root": "spec",
  "settings": {
    "@gsd/core": {
      "github_pat": "ghp_MISSPELTLEAK",
      "brave_key": "BSA_MISSPELTLEAK",
      "nonsense_key": "LEAKME3",
      "auth": {"x": ["LEAKME5"]},
      "profile": "gsd-nope"
    }
  }
}"#,
    );
    assert!(out.contains("'github_pat' is not a setting"), "{out}");
    assert!(out.contains("'auth' is not a setting"), "{out}");
    for leak in ["ghp_MISSPELTLEAK", "BSA_MISSPELTLEAK", "LEAKME3", "LEAKME5"] {
        assert!(!out.contains(leak), "{leak} in {out}");
    }
    assert!(out.contains(r#""github_pat": "#), "{out}");
    // A declared setting's E086 keeps its use: the value it is about is shown.
    assert!(out.contains(r#""profile": "gsd-nope""#), "{out}");
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_non_object_settings_value_and_every_provider_setting_are_masked() {
    // A value where an extension's settings object belongs names no setting, and no declaration covers a
    // provider's settings, its extension loaded or not.
    let out = check(
        r#"{"extensions": ["@gsd/core"], "name": "p", "spec_root": "spec", "settings": {"@gsd/core": "LEAK_NONOBJ", "@acme/x": {"a": 1}}, "providers": [{"scheme": "gh", "alias": "github", "extension": "@gsd/core", "settings": {"pat": "LEAK_PROV_LOADED"}}, {"scheme": "gl", "alias": "gitlab", "extension": "@acme/gl", "settings": {"deep": {"k": "LEAK_PROV2"}, "pat": "LEAK_PROV2"}}]}"#,
    );
    assert!(out.contains("must be an object"), "{out}");
    assert!(out.contains("W166"), "{out}");
    for leak in ["LEAK_NONOBJ", "LEAK_PROV_LOADED", "LEAK_PROV2"] {
        assert!(!out.contains(leak), "{leak} in {out}");
    }
    assert!(out.contains(r#""providers": [{"scheme": "gh""#), "{out}");
}
