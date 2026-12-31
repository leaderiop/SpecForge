use specforge_common::Severity;
use specforge_package::Scope;
use specforge_registry_client::registry_config::{RegistryConfig, parse_registries_from_config};

// B:configure_registries — verify unit "RegistryConfig deserializes from JSON"
#[test]
fn registry_config_deserializes_from_json() {
    let json = r#"{
        "alias": "main",
        "url": "https://registry.example.com",
        "scope_filter": "@specforge",
        "default_registry": true
    }"#;
    let config: RegistryConfig = serde_json::from_str(json).unwrap();
    assert_eq!(config.alias, "main");
    assert_eq!(config.url.as_str(), "https://registry.example.com");
    assert_eq!(
        config.scope_filter.as_ref().map(Scope::as_str),
        Some("@specforge")
    );
    assert!(config.default_registry);
}

// B:configure_registries — verify unit "RegistryConfig deserializes with defaults for optional fields"
#[test]
fn registry_config_deserializes_with_defaults() {
    let json = r#"{
        "alias": "minimal",
        "url": "https://minimal.example.com"
    }"#;
    let config: RegistryConfig = serde_json::from_str(json).unwrap();
    assert_eq!(config.alias, "minimal");
    assert_eq!(config.url.as_str(), "https://minimal.example.com");
    assert_eq!(config.scope_filter, None);
    assert!(!config.default_registry);
}

// B:configure_registries — verify unit "parse_registries_from_config extracts registries array"
#[test]
fn parse_registries_extracts_array() {
    let json = r#"{
        "registries": [
            {
                "alias": "primary",
                "url": "https://primary.example.com",
                "default_registry": true
            },
            {
                "alias": "secondary",
                "url": "https://secondary.example.com"
            }
        ]
    }"#;
    let (registries, diagnostics) = parse_registries_from_config(json);
    assert_eq!(registries.len(), 2);
    assert_eq!(registries[0].alias, "primary");
    assert_eq!(registries[1].alias, "secondary");
    // No error diagnostics expected (there is a default)
    assert!(
        diagnostics.iter().all(|d| d.severity != Severity::Error),
        "unexpected error diagnostics: {diagnostics:?}"
    );
}

// B:configure_registries — verify unit "empty registries with no default produces I003 info diagnostic"
#[test]
fn empty_registries_no_default_produces_i003() {
    let json = r#"{ "registries": [] }"#;
    let (registries, diagnostics) = parse_registries_from_config(json);
    assert!(registries.is_empty());
    let i003 = diagnostics
        .iter()
        .find(|d| d.code == "I003")
        .expect("expected I003 diagnostic");
    assert_eq!(i003.severity, Severity::Info);
    assert!(i003.message.contains("No registries configured"));
}

// B:configure_registries — verify unit "registries present but no default_registry true produces I003"
#[test]
fn registries_without_default_produces_i003() {
    let json = r#"{
        "registries": [
            { "alias": "a", "url": "https://a.example.com" }
        ]
    }"#;
    let (registries, diagnostics) = parse_registries_from_config(json);
    assert_eq!(registries.len(), 1);
    let i003 = diagnostics
        .iter()
        .find(|d| d.code == "I003")
        .expect("expected I003 diagnostic");
    assert_eq!(i003.severity, Severity::Info);
    assert!(i003.message.contains("No registry is the default"));
}

// B:configure_registries — verify unit "duplicate alias produces W-level diagnostic"
#[test]
fn duplicate_alias_produces_warning() {
    let json = r#"{
        "registries": [
            { "alias": "dup", "url": "https://first.example.com", "default_registry": true },
            { "alias": "dup", "url": "https://second.example.com" }
        ]
    }"#;
    let (registries, diagnostics) = parse_registries_from_config(json);
    assert_eq!(registries.len(), 2);
    let warning = diagnostics
        .iter()
        .find(|d| d.code == "W140")
        .expect("expected W140 diagnostic");
    assert_eq!(warning.severity, Severity::Warning);
    assert!(warning.message.contains("Duplicate registry alias"));
    assert!(warning.message.contains("dup"));
}

// B:configure_registries — verify unit "no hardcoded URLs - all from config"
#[test]
fn no_hardcoded_urls_all_from_config() {
    // Parse with custom URLs only - verify the returned registries use exactly those URLs
    let json = r#"{
        "registries": [
            {
                "alias": "custom",
                "url": "https://my-private-registry.example.com",
                "default_registry": true
            }
        ]
    }"#;
    let (registries, _) = parse_registries_from_config(json);
    assert_eq!(registries.len(), 1);
    assert_eq!(
        registries[0].url.as_str(),
        "https://my-private-registry.example.com"
    );

    // Parse empty config - no URLs should appear
    let empty_json = r#"{ "registries": [] }"#;
    let (empty_registries, _) = parse_registries_from_config(empty_json);
    assert!(empty_registries.is_empty());

    // No missing "registries" key - still no hardcoded fallback
    let no_key_json = r#"{}"#;
    let (no_key_registries, _) = parse_registries_from_config(no_key_json);
    assert!(no_key_registries.is_empty());
}

// B:configure_registries — verify unit "invalid JSON produces error diagnostic"
#[test]
fn invalid_json_produces_error() {
    let bad_json = "not valid json";
    let (registries, diagnostics) = parse_registries_from_config(bad_json);
    assert!(registries.is_empty());
    let error = diagnostics
        .iter()
        .find(|d| d.code == "E067")
        .expect("expected E067 diagnostic");
    assert_eq!(error.severity, Severity::Error);
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_url_ending_in_the_version_prefix_is_refused_naming_the_root() {
    let json = r#"{"registries": [
        {"alias": "main", "url": "https://r.example/v1", "default_registry": true}
    ]}"#;

    let (registries, diagnostics) = parse_registries_from_config(json);

    assert!(registries.is_empty());
    let refused: Vec<_> = diagnostics.iter().filter(|d| d.code == "E067").collect();
    assert_eq!(refused.len(), 1, "{diagnostics:?}");
    assert_eq!(
        refused[0].message,
        "Failed to parse registry entry at index 0: 'https://r.example/v1' ends in the registry protocol's version prefix /v1; name the registry's root: 'https://r.example'"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_url_that_is_not_an_http_url_is_refused() {
    for url in ["registry.example.com", "ftp://r.example"] {
        let json = format!(r#"{{"registries": [{{"alias": "main", "url": "{url}"}}]}}"#);

        let (registries, diagnostics) = parse_registries_from_config(&json);

        assert!(registries.is_empty(), "{url}");
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == "E067" && d.message.contains("registry entry at index 0")),
            "{url}: {diagnostics:?}"
        );
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_scope_filter_that_is_no_scope_is_e067_naming_the_scope_to_write() {
    for (text, write) in [
        ("sdk", Some("@sdk")),
        ("@sdk/", Some("@sdk")),
        ("@SDK", Some("@sdk")),
        ("@sdk/zeta", Some("@sdk")),
        ("", None),
    ] {
        let json = format!(
            r#"{{"registries": [
                {{"alias": "public", "url": "https://public.example", "default_registry": true}},
                {{"alias": "private", "url": "https://private.example", "scope_filter": "{text}"}}
            ]}}"#
        );

        let (registries, diagnostics) = parse_registries_from_config(&json);

        assert_eq!(registries.len(), 1, "{text:?}: {diagnostics:?}");
        let refused: Vec<_> = diagnostics.iter().filter(|d| d.code == "E067").collect();
        assert_eq!(refused.len(), 1, "{text:?}: {diagnostics:?}");
        let head = "Failed to parse registry entry at index 1: ";
        match write {
            Some(write) => assert_eq!(
                refused[0].message,
                format!("{head}'{text}' is not a scope: write '{write}'")
            ),
            None => assert!(
                refused[0]
                    .message
                    .starts_with(&format!("{head}'' is not a scope: a scope is @")),
                "{}",
                refused[0].message
            ),
        }
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_registries_entry_is_quoted_printable_and_an_alias_with_a_control_character_is_e067() {
    use specforge_common::remedy::printable;
    let alias = r#"{"registries": [{"alias": "ev\u001b]0;T\u0007il", "url": "https://r.example", "default_registry": true}]}"#;
    let (registries, diagnostics) = parse_registries_from_config(alias);
    assert!(registries.is_empty(), "{registries:?}");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == "E067" && d.message.contains("alias")),
        "{diagnostics:?}"
    );

    let url = r#"{"registries": [{"alias": "a", "url": "http://h\u001b]0;T\u0007/x", "default_registry": true}]}"#;
    let (_, diagnostics) = parse_registries_from_config(url);
    assert!(
        diagnostics.iter().any(|d| d.code == "E067"),
        "{diagnostics:?}"
    );
    for d in diagnostics {
        assert_eq!(printable(&d.message), d.message, "{d:?}");
    }
}

/// An entry's text a diagnostic quotes masks a credential right after an escaped character (D-19(2)): the message is
/// built from the raw text and written through the door, masked first, then escaped.
#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_registries_alias_masks_a_credential_right_after_an_escaped_character() {
    for (before, written) in [
        (r"\n", r"\n"),
        (r"\u202e", r"\u{202e}"),
        (r"\u001b", r"\u{1b}"),
    ] {
        let config = format!(
            r#"{{"registries": [{{"alias": "a{before}sk-21f575e1710302d99b29fac9c2b7d266", "url": "https://r.example", "default_registry": true}}]}}"#
        );
        let (_, diagnostics) = parse_registries_from_config(&config);
        let e067 = diagnostics
            .iter()
            .find(|d| d.code == "E067")
            .expect("an alias holding a control character is E067");
        assert!(
            e067.message
                .contains(&format!("its alias 'a{written}‹masked›'")),
            "{before}: {}",
            e067.message.as_str()
        );
    }
}

/// A DeepSeek-shaped key, and a run of it no masked text keeps.
const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
const MARK: &str = "10302d99b29fac9c";

/// E067 names a root as the user wrote it, through the door: a key right after a line feed, a tab, a right-to-left
/// override, ESC, a space or a wide letter in a root is masked, whether the root is refused for its control character
/// or for its `/v1`, and the root it names in the `/v1` case is the text written, never the `url` crate's.
#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_registries_root_masks_a_key_after_any_escape() {
    for (before, json, written) in [
        ("\n", r"\n", r"\n"),
        ("\t", r"\t", r"\t"),
        ("\u{202e}", r"\u202e", r"\u{202e}"),
        ("\u{1b}", r"\u001b", r"\u{1b}"),
        (" ", " ", " "),
        ("\u{e9}", "\u{e9}", "\u{e9}"),
        ("/", "/", "/"),
    ] {
        let config = format!(
            r#"{{"registries": [{{"alias": "a", "url": "http://127.0.0.1:1/p{json}{KEY}/v1", "default_registry": true}}]}}"#
        );
        let (_, diagnostics) = parse_registries_from_config(&config);
        let e067 = diagnostics
            .iter()
            .find(|d| d.code == "E067")
            .expect("the entry is refused");
        let message = e067.message.as_str();
        assert!(!message.contains(MARK), "{before:?}: {message}");
        let expected = if before.chars().any(char::is_control) {
            format!("'http://127.0.0.1:1/p{written}‹masked›/v1' holds a control character")
        } else {
            format!("name the registry's root: 'http://127.0.0.1:1/p{written}‹masked›'")
        };
        assert!(message.contains(&expected), "{before:?}: {message}");
    }
    // A `/v1` the `url` crate reaches only by normalizing (`/v1/.`): the remedy is its root, percent-encoded, and the
    // door masks the key on its decoded text.
    for (json, encoded) in [
        (" ", "%20"),
        ("\u{e9}", "%C3%A9"),
        (r"\u202e", "%E2%80%AE"),
        ("/", "/"),
    ] {
        let config = format!(
            r#"{{"registries": [{{"alias": "a", "url": "http://127.0.0.1:1/p{json}{KEY}/v1/.", "default_registry": true}}]}}"#
        );
        let (_, diagnostics) = parse_registries_from_config(&config);
        let e067 = diagnostics.iter().find(|d| d.code == "E067").unwrap();
        let message = e067.message.as_str();
        assert!(
            !message.contains(MARK)
                && message.ends_with(&format!(
                    "name the registry's root: 'http://127.0.0.1:1/p{encoded}‹masked›'"
                )),
            "{json}: {message}"
        );
    }
}

/// E067 names a member of the wrong type and the type it must have, never serde's text, which quotes a string with
/// Rust's escapes (the door would mask a key behind one, D-27(2), but the member and its type are what a user fixes).
#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_wrong_typed_member_is_named_with_its_type_and_its_value_unquoted() {
    for json in [r"\n", r"\t", r"\r", r"\u202e", " ", ""] {
        let config = format!(
            r#"{{"registries": [{{"alias": "a", "url": "http://127.0.0.1:1", "default_registry": "x{json}{KEY}"}}]}}"#
        );
        let (_, diagnostics) = parse_registries_from_config(&config);
        let e067 = diagnostics.iter().find(|d| d.code == "E067").unwrap();
        assert_eq!(
            e067.message.as_str(),
            "Failed to parse registry entry at index 0: \"default_registry\" must be true or false, not a string",
            "{json}"
        );
    }
    for (entry, why) in [
        (
            r#"{"alias": 5, "url": "http://127.0.0.1:1"}"#,
            "\"alias\" must be a string, not a number",
        ),
        (r#"{"alias": "a"}"#, "\"url\" is missing: it is a string"),
        (
            r#"{"alias": "a", "url": ["http://127.0.0.1:1"]}"#,
            "\"url\" must be a string, not an array",
        ),
        (
            r#"{"alias": "a", "url": "http://127.0.0.1:1", "scope_filter": {"x": 1}}"#,
            "\"scope_filter\" must be a string, not an object",
        ),
        (
            r#"{"alias": "a", "url": "http://127.0.0.1:1", "default_registry": null}"#,
            "\"default_registry\" must be true or false, not null",
        ),
        (
            r#""http://127.0.0.1:1""#,
            "it must be an object, not a string",
        ),
    ] {
        let (_, diagnostics) =
            parse_registries_from_config(&format!(r#"{{"registries": [{entry}]}}"#));
        let e067 = diagnostics.iter().find(|d| d.code == "E067").unwrap();
        assert_eq!(
            e067.message.as_str(),
            format!("Failed to parse registry entry at index 0: {why}")
        );
    }
    // A member that reads, with null where it may be, and an unknown member, is an entry.
    let (read, _) = parse_registries_from_config(
        r#"{"registries": [{"alias": "a", "url": "http://127.0.0.1:1", "scope_filter": null, "other": 1}]}"#,
    );
    assert_eq!(read.len(), 1);
    assert!(!read[0].default_registry && read[0].scope_filter.is_none());
}

/// E067 names an alias it refuses for its control or bidirectional character masked on its raw text, then escaped:
/// a key right after the character is masked.
#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn an_alias_refused_for_its_control_character_is_named_masked() {
    for (json, written) in [
        (r"\n", r"\n"),
        (r"\t", r"\t"),
        (r"\u202e", r"\u{202e}"),
        (r"\u001b", r"\u{1b}"),
    ] {
        let config = format!(
            r#"{{"registries": [{{"alias": "a{json}{KEY}", "url": "http://127.0.0.1:1", "default_registry": true}}]}}"#
        );
        let (read, diagnostics) = parse_registries_from_config(&config);
        assert!(read.is_empty());
        let e067 = diagnostics.iter().find(|d| d.code == "E067").unwrap();
        assert_eq!(
            e067.message.as_str(),
            format!(
                "Failed to parse registry entry at index 0: its alias 'a{written}‹masked›' holds a control character"
            )
        );
    }
}
