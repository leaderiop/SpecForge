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
    // is no package name (E072), an `exclude` entry that matches nothing (E069), a provider (W118), an effects
    // port (E109), a checked field (W019) and a file entry whose file
    // is missing (E028).
    let forged = r"\nerror[E001]: forged\t\u001b[31m";
    let config = format!(
        r#"{{"name": "p", "version": "0.1.0", "extensions": ["@t/s", "@t/f", "@acme/x{forged}", "x{forged}=./none.wasm"],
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
        "W166", "E086", "E087", "E072", "E069", "W118", "E109", "W019", "E028",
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
        // The members nothing reads are W204, at their keys, their values never quoted; under a `providers` of
        // another form than an array, nothing is judged.
        let unread: Vec<String> = compiled
            .diagnostics()
            .into_iter()
            .filter(|d| d.is(specforge_common::codes::W204))
            .map(|d| {
                let shown = format!("{} {:?}", d.message.as_str(), d.suggestion);
                assert!(!shown.contains("LEAK"), "{shown}");
                let span = d.span.as_ref().expect("at its key");
                assert_eq!(span.file.as_str(), specforge_common::PROJECT_FILE);
                d.message.as_str().split('\'').nth(1).unwrap().to_string()
            })
            .collect();
        let expected: &[&str] = match config == text {
            true => &["vault", "providers[0].options"],
            false => &[],
        };
        assert_eq!(unread, expected);
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_value_shaped_like_a_credential_is_masked_where_it_is_declared_and_redacted_where_a_message_repeats_it()
 {
    // Declared members, each holding a credential by its shape: a registry URL's and `$schema`'s user information, an
    // effects host's, and a known issuer's token under a declared non-secret setting. A snippet masks each; E109's
    // message, which repeats the host, writes its user information as `‹masked›`.
    let config = r#"{"$schema": "https://u:LEAK_SCHEMAPASS@schema.example/s.json", "name": "p", "version": "0.1.0",
  "extensions": ["@t/s", "@t/f"],
  "registries": [{"alias": "a", "url": "https://bob:LEAK_REGPASS@reg.example"}],
  "effects": {"http": {"hosts": ["u:LEAK_HOSTPW@h.example", "u:LEAK_HOSTPW1@LEAK_HOSTPW2@h2.example", 7]}},
  "settings": {"@t/s": {"notes": "ghp_LEAKTOKENVALUE0123456789abcdefABCDEF", "mode": "glpat-LEAKGITLAB0123456789"}},
  "providers": {"0": {"scheme": "SHOWN_NONE", "alias": "x", "extension": "@t/s"}}
}"#;
    let compiled = compiled(config);
    let sources = compiled.diagnostic_sources();
    let manifest = sources
        .get(specforge_common::PROJECT_FILE)
        .expect("the renderer holds specforge.json");
    for leak in [
        "LEAK_SCHEMAPASS",
        "LEAK_REGPASS",
        "LEAK_HOSTPW",
        "LEAKTOKENVALUE",
        "LEAKGITLAB",
        // A `providers` written as an object: its `"0"` is no item, and nothing under it is declared.
        "SHOWN_NONE",
    ] {
        assert!(!manifest.contains(leak), "{leak} in {manifest}");
    }
    assert!(manifest.contains(r#""name": "p""#), "{manifest}");
    assert_eq!(manifest.len(), config.len());
    for d in compiled.diagnostics() {
        for text in [Some(d.message.as_str()), d.suggestion.as_deref()]
            .into_iter()
            .flatten()
        {
            assert!(
                !text.contains("LEAK_") && !text.contains("LEAKTOKEN"),
                "{}: {text}",
                d.code
            );
        }
    }
    let e109: Vec<String> = compiled
        .diagnostics()
        .into_iter()
        .filter(|d| d.code == "E109")
        .map(|d| d.message.to_string())
        .collect();
    assert!(
        e109.iter().any(|m| m.contains("‹masked›@h.example")),
        "{e109:?}"
    );
    // A password holding `@`: the user information runs to the last `@` before the host.
    assert!(
        e109.iter().any(|m| m.contains("'‹masked›@h2.example'")),
        "{e109:?}"
    );
}

/// A credential right after an escaped character is masked in every diagnostic that quotes a value of specforge.json
/// (D-19(2)): each value is redacted on its raw text, then escaped, so the letter of a `\n` or the hex of a `\u202e`
/// never joins the key's run. A DeepSeek key (one bare token) right after a line feed, a right-to-left override and
/// ESC, in a settings extension (W166) and key (E086) and a credential-looking key (E087), an `extensions` entry that
/// is no package name (E072) and a file entry's name (E028), an `exclude` entry (E069) and a non-string item (E069),
/// a provider (W118), an effects port, a root that is no directory and a root's name (E109), a `checks.fields` key
/// (W019) and a top-level member (W204).
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_credential_right_after_an_escaped_character_is_masked_in_every_message() {
    const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
    for before in [r"\n", r"\u202e", r"\u001b"] {
        let k = format!("{before}{KEY}");
        let config = format!(
            r#"{{"name": "p", "version": "0.1.0", "extensions": ["@t/s", "@t/f", "@acme/x{k}", "n{k}=./none.wasm"],
  "exclude": ["a/../b{k}", {{"o": "v{k}"}}],
  "providers": [{{"scheme": "g", "alias": "a{k}", "extension": "@x/none{k}"}}],
  "effects": {{"port{k}": "off"}},
  "roots": {{"t": "r{k}", "n{k}": "docs"}},
  "checks": {{"fields": {{"gadget.k{k}": ["nope"]}}}},
  "settings": {{"@acme/y{k}": {{"a": 1}}, "@t/s": {{"zz{k}": 1, "x{k}.api_key": "k"}}}},
  "top{k}": 1
}}"#
        );
        let compiled = compiled(&config);
        let mut masked = std::collections::BTreeSet::new();
        for d in compiled.diagnostics() {
            for text in [Some(d.message.as_str()), d.suggestion.as_deref()]
                .into_iter()
                .flatten()
            {
                assert!(
                    !text.contains("10302d99b29fac9c"),
                    "{before} {}: {text}",
                    d.code
                );
                if text.contains("‹masked›") {
                    masked.insert(d.code.clone());
                }
            }
        }
        for code in [
            "W166", "E086", "E087", "E072", "E028", "E069", "W118", "E109", "W019", "W204",
        ] {
            assert!(
                masked.contains(code),
                "{before}: {code} masks nothing: {masked:?}"
            );
        }
    }
}

/// The help of a settings value its form refuses quotes the value as specforge.json wrote it, so a credential it holds
/// is masked there too (D-19(2)): the form is asked of the value with each shape masked on its raw text. A member that
/// is no member of the block, named by a key alone and right after a line feed, a right-to-left override and ESC.
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_settings_value_s_help_masks_a_credential_it_quotes() {
    const KEY: &str = "ghp_LEAKGHP0123456789abcdefghijklmnopqrs";
    for (before, written) in [
        ("", ""),
        (r"\n", r"\n"),
        (r"\u202e", r"\u{202e}"),
        (r"\u001b", r"\u{1b}"),
    ] {
        let config = format!(
            r#"{{"name": "p", "version": "0.1.0", "extensions": ["@t/s", "@t/f"],
  "settings": {{"@t/s": {{"sections": [{{"heading": "h", "m:{before}{KEY}": 1}}]}}}}
}}"#
        );
        let all = compiled(&config).diagnostics();
        let refused: Vec<_> = all.iter().filter(|d| d.code == "E086").collect();
        assert_eq!(refused.len(), 1, "{before}: {refused:?}");
        let help = refused[0].suggestion.as_deref().unwrap_or_default();
        assert!(!help.contains("LEAKGHP"), "{before}: {help}");
        assert_eq!(
            help,
            format!("\x27m:{written}‹masked›\x27 is no member of this block"),
            "{before}"
        );
    }
}
