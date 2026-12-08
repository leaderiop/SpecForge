//! What `specforge.json` text reaches a person: a key, a name or an entry a diagnostic quotes is written on one line,
//! its line breaks and control characters escaped where the message is built, so no quoted text forges a line of
//! its own; and a snippet of the file shows a value only where the host's schema or a loaded extension declares it.

use std::sync::Arc;

use specforge_project::testing::{
    FOLLOWER_EXTENSION, SETTINGS_EXTENSION, TestProject, follower_extension, settings_extension,
};
use specforge_wasm::testing::InProcessRuntime;

/// `config` compiled with the settings test extensions loaded.
fn compiled(config: &str) -> specforge_project::CompiledProject {
    let runtime = Arc::new(
        InProcessRuntime::new()
            .with(settings_extension)
            .with(follower_extension),
    );
    TestProject::new()
        .enabling(&[SETTINGS_EXTENSION, FOLLOWER_EXTENSION])
        .installing_enabled()
        .raw_config(config)
        .file("a.spec", "gadget a \"A\" {}\n")
        .compile_in(runtime)
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn every_manifest_text_a_diagnostic_quotes_stays_on_its_line() {
    // Each holds a line feed (a decoded `\n`), a tab and ESC: a settings key under an extension not loaded (W166),
    // one the loaded extension does not declare (E086), a credential-looking one (E087), an `extensions` entry that
    // is no package name (E072), an `exclude` entry that matches nothing (E069), a provider (W118), an effects port
    // (E109) and a checked field (W019).
    let forged = r"\nerror[E001]: forged\t\u001b[31m";
    let config = format!(
        r#"{{"name": "p", "version": "0.1.0", "extensions": ["@t/s", "@t/f", "@acme/x{forged}"],
  "exclude": ["a/../b{forged}"],
  "providers": [{{"scheme": "g{forged}", "alias": "a{forged}", "extension": "@x/none{forged}"}}],
  "effects": {{"port{forged}": "off"}},
  "checks": {{"fields": {{"gadget.k{forged}": ["nope"]}}}},
  "settings": {{
    "@acme/y{forged}": {{"a": 1}},
    "@t/s": {{"zz{forged}": 1, "x{forged}_api_key": "k"}}
  }}
}}"#
    );
    let compiled = compiled(&config);
    let mut seen = std::collections::BTreeSet::new();
    for d in compiled.diagnostics() {
        let quoted = d.message.contains("forged")
            || d.suggestion
                .as_deref()
                .is_some_and(|s| s.contains("forged"));
        if !quoted {
            continue;
        }
        seen.insert(d.code.clone());
        for text in [Some(d.message.as_str()), d.suggestion.as_deref()]
            .into_iter()
            .flatten()
        {
            assert!(!text.contains(char::is_control), "{}: {text:?}", d.code);
            assert!(!text.contains('\u{202e}'), "{}: {text:?}", d.code);
        }
        assert!(
            d.message.contains(r"\nerror[E001]: forged\t\u{1b}[31m"),
            "{}: {:?}",
            d.code,
            d.message
        );
    }
    for code in [
        "W166", "E086", "E087", "E072", "E069", "W118", "E109", "W019",
    ] {
        assert!(
            seen.contains(code),
            "{code} quotes no forged text: {seen:?}"
        );
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_snippet_shows_only_what_the_schema_or_a_loaded_extension_declares() {
    // Masked: a top-level member the host's schema does not declare, a provider's member it does not declare, a
    // `providers` that is not an array (and all under it), a value of another form than the schema's. Shown: the
    // schema's own members in their form, and a declared setting of a loaded extension.
    let text = r#"{"name": "p", "version": "0.1.0", "extensions": ["@t/s", "@t/f"], "vault": {"gh": "LEAK_TOP"},
  "providers": [{"scheme": "gh", "alias": "github", "extension": "@t/s", "options": {"value": "LEAK_PROVOPT"}}],
  "spec_root": {"x": "LEAK_FORM"}, "facts": {"retain": "LEAK_RETAIN"},
  "settings": {"@t/s": {"mode": "on"}}
}"#;
    let flat = r#"{"name": "p", "extensions": ["@t/s"], "providers": {"settings": {"foo": "LEAK_PFLAT"}}, "settings": {"@t/s": {"mode": "on"}}}"#;
    for (config, shown) in [
        (
            text,
            &[
                r#""name": "p""#,
                r#""scheme": "gh""#,
                r#""alias": "github""#,
                r#""extensions": ["@t/s", "@t/f"]"#,
                r#""mode": "on""#,
            ][..],
        ),
        (flat, &[r#""name": "p""#, r#""mode": "on""#][..]),
    ] {
        let compiled = compiled(config);
        let sources = compiled.diagnostic_sources();
        let manifest = sources
            .get(specforge_common::PROJECT_FILE)
            .expect("the renderer holds specforge.json");
        for leak in [
            "LEAK_TOP",
            "LEAK_PROVOPT",
            "LEAK_FORM",
            "LEAK_RETAIN",
            "LEAK_PFLAT",
        ] {
            assert!(!manifest.contains(leak), "{leak} in {manifest}");
        }
        for text in shown {
            assert!(manifest.contains(text), "{text} not in {manifest}");
        }
        assert_eq!(manifest.len(), config.len());
    }
}
