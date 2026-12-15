use specforge_registry_client::credentials::{CredentialEntry, CredentialStore};
use specforge_registry_client::{RegistryCredential, RegistryError};
use specforge_registry_wire::RegistryRoot;
use tempfile::TempDir;

fn root(name: &str) -> RegistryRoot {
    RegistryRoot::parse(&format!("https://{name}.invalid")).unwrap()
}

fn token(token: &str) -> CredentialEntry {
    CredentialEntry::Token {
        token: token.to_string(),
        expires_at: None,
    }
}

#[test]
fn roundtrip_credentials() {
    let dir = TempDir::new().unwrap();

    let mut store = CredentialStore::empty(dir.path());
    store
        .registries
        .insert(root("default"), token("sfr_test_token_123"));
    store
        .registries
        .insert(root("private"), token("priv_token_456"));

    store.write().unwrap();
    let loaded = CredentialStore::read(dir.path()).unwrap();

    assert_eq!(loaded.registries.len(), 2);
    assert!(loaded.registries.contains_key(&root("default")));
    assert!(loaded.registries.contains_key(&root("private")));
}

#[test]
fn read_nonexistent_returns_empty() {
    let dir = TempDir::new().unwrap();
    let store = CredentialStore::read(dir.path()).unwrap();
    assert!(store.registries.is_empty());
}

#[test]
fn get_credential_returns_bearer() {
    let mut store = CredentialStore::empty("unused");
    store
        .registries
        .insert(root("myregistry"), token("my_token"));

    let cred = store.credential(&root("myregistry")).unwrap().unwrap();
    assert_eq!(cred.root, root("myregistry"));
    assert_eq!(cred.token(), "my_token");
}

#[test]
fn a_store_keyed_by_aliases_is_unreadable() {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("credentials.json"),
        r#"{"format_version":2,"registries":{"main":{"token_env":"X"}}}"#,
    )
    .unwrap();

    let error = CredentialStore::read(dir.path()).unwrap_err();

    // The key at fault is not quoted: a key of the file may hold a credential.
    assert_eq!(error.code, "R012");
    assert!(
        error.message.contains("a key of \"registries\"") && !error.message.contains("main"),
        "{}",
        error.message
    );
}

/// What the url crate made of a root written with a line feed before a key, as an older binary kept it in the store:
/// the key glued to the word before it, which no shape rule can tell from a path segment. Each with the run of it a
/// masked text never keeps.
const GLUED: [(&str, &str); 3] = [
    (
        "http://127.0.0.1:1/psk-21f575e1710302d99b29fac9c2b7d266",
        "10302d99b29fac9c",
    ),
    (
        "http://127.0.0.1:1/pghp_LEAKGHP0123456789abcdefghijklmnopqrs",
        "LEAKGHP",
    ),
    ("http://127.0.0.1:1/pAKIALEAKAKIA01234567", "LEAKAKIA"),
];

/// Every entry kind under each glued root, as `registries` holds them.
fn glued_registries() -> serde_json::Value {
    let mut registries = serde_json::Map::new();
    for (root, _) in GLUED {
        registries.insert(
            root.to_string(),
            serde_json::json!({"token_env": "SPECFORGE_D21_UNSET"}),
        );
        registries.insert(
            format!("{root}/f"),
            serde_json::json!({"token_file": "/nonexistent/specforge-d21-token"}),
        );
        registries.insert(
            format!("{root}/x"),
            serde_json::json!({"token": "t", "expires_at": "2020-01-01T00:00:00Z"}),
        );
        registries.insert(format!("{root}/o"), serde_json::json!({"token": "t"}));
    }
    serde_json::Value::Object(registries)
}

/// `store` is refused as R012, and so is doctor's one line for it: no key, no root and no entry of the file is
/// quoted, and the remedy is to delete it and log in again.
fn refused_quoting_nothing(store: &serde_json::Value) {
    use specforge_registry_client::credential_health::credential_health;
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("credentials.json"), store.to_string()).unwrap();
    let quotes =
        |text: &str| text.contains("127.0.0.1") || GLUED.iter().any(|(_, m)| text.contains(m));

    let refusal = CredentialStore::read(dir.path()).unwrap_err();
    let suggestion = refusal.suggestion.clone().unwrap_or_default();
    let shown = format!("{} {suggestion}", refusal.message.as_str());
    assert_eq!(refusal.code, "R012", "{store}: {shown}");
    assert!(
        suggestion.contains("delete") && suggestion.contains("specforge login"),
        "{store}: {shown}"
    );
    assert!(!quotes(&shown), "{store}: {shown}");

    let health = credential_health(
        dir.path(),
        &dir.path().join("signing-key.json"),
        chrono::Utc::now(),
    );
    assert_eq!((health.failures, health.lines.len()), (1, 1), "{health:?}");
    assert!(!quotes(&health.lines[0].text), "{store}: {health:?}");
}

/// A store an older binary wrote carries no format marker: it is refused whole, never read and never masked wider.
#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn a_store_an_older_binary_wrote_is_refused_and_quotes_none_of_its_keys() {
    refused_quoting_nothing(&serde_json::json!({"registries": glued_registries()}));
}

/// The marker is the one value this build writes: any other is refused as a store without one.
#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn a_store_whose_format_marker_is_another_value_is_refused() {
    for marker in [
        serde_json::json!(1),
        serde_json::json!(3),
        serde_json::json!("2"),
        serde_json::json!(2.0),
        serde_json::json!(null),
        serde_json::json!({"version": 2}),
    ] {
        refused_quoting_nothing(
            &serde_json::json!({"format_version": marker, "registries": glued_registries()}),
        );
    }
}

/// A key this build would not write back unchanged is refused the same way, quoting nothing: a store holds each root as
/// the `url` crate writes it, without a trailing `/`.
#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn a_root_this_build_would_not_write_back_is_refused() {
    for key in [
        "http://127.0.0.1:1/",
        "HTTP://127.0.0.1:1",
        "http://127.0.0.1:01",
        " http://127.0.0.1:1",
        "http://127.0.0.1:1/p sk-21f575e1710302d99b29fac9c2b7d266",
        "http://127.0.0.1:1/p\u{e9}sk-21f575e1710302d99b29fac9c2b7d266",
        "http://127.0.0.1:1/p\u{202e}sk-21f575e1710302d99b29fac9c2b7d266",
        "http://127.0.0.1:1/p\nsk-21f575e1710302d99b29fac9c2b7d266",
        "http://127.0.0.1:1/p/v1",
    ] {
        let mut registries = glued_registries();
        registries[key] = serde_json::json!({"token_env": "SPECFORGE_D21_UNSET"});
        refused_quoting_nothing(
            &serde_json::json!({"format_version": 2, "registries": registries}),
        );
    }
}

/// What this build writes it reads back as it was, its marker first: each entry kind, and a root the `url` crate
/// percent-encodes. A store written by hand with the marker reads too.
#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn a_current_store_round_trips() {
    use specforge_registry_client::credentials::TokenReference;
    let dir = TempDir::new().unwrap();
    let encoded = RegistryRoot::parse("http://127.0.0.1:1/p\u{202e}x").unwrap();
    let mut store = CredentialStore::empty(dir.path());
    store.keep_reference(root("env"), TokenReference::Env("SPECFORGE_D21_VAR".into()));
    store.keep_reference(root("file"), TokenReference::File("/t".into()));
    store.registries.insert(root("token"), token("t"));
    store.registries.insert(encoded.clone(), token("u"));
    store.write().unwrap();

    let path = dir.path().join("credentials.json");
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["format_version"], 2, "{written}");
    assert!(
        written["registries"]
            .get("http://127.0.0.1:1/p%E2%80%AEx")
            .is_some(),
        "{written}"
    );

    let read = CredentialStore::read(dir.path()).unwrap();
    assert_eq!(read.registries.len(), 4);
    for (root, entry) in &store.registries {
        assert_eq!(
            format!("{:?}", read.registries[root]),
            format!("{entry:?}"),
            "{root}"
        );
    }
    read.write().unwrap();
    let again: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(again, written);

    std::fs::write(
        &path,
        r#"{"format_version": 2, "registries": {"https://hand.invalid": {"token": "h"}}}"#,
    )
    .unwrap();
    let by_hand = CredentialStore::read(dir.path()).unwrap();
    let credential = by_hand.credential(&root("hand")).unwrap().unwrap();
    assert_eq!(credential.token(), "h");
}

#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn a_credentials_debug_never_shows_its_token() {
    let credential = RegistryCredential::new(root("a"), "secret-token-value");
    let shown = format!("{credential:?}");
    assert!(shown.contains("‹masked›"), "{shown}");
    assert!(!shown.contains("secret"), "{shown}");
}

#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn a_401_is_r001_naming_how_to_log_in_again() {
    let diagnostic = RegistryError::Unauthorized {
        guidance: "token expired or invalid".to_string(),
    }
    .to_diagnostic();
    assert_eq!(diagnostic.code, "R001");
    assert!(
        diagnostic
            .suggestion
            .unwrap()
            .contains("specforge login --registry"),
    );
}

#[test]
fn remove_credential() {
    let dir = TempDir::new().unwrap();
    let mut store = CredentialStore::empty(dir.path());
    store.registries.insert(root("temp"), token("token"));
    assert!(store.forget(&root("temp")));
    assert!(!store.forget(&root("temp")));
    assert!(store.registries.is_empty());
}

/// A DeepSeek-shaped key, and a run of it no masked text keeps.
const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
const MARK: &str = "10302d99b29fac9c";

/// The roots a key may sit in: right after `/`, and right after a space, a wide letter or a right-to-left override,
/// each as the user wrote it, with the `url` crate's text of it (what a login keeps in the store).
fn key_roots() -> Vec<(String, String)> {
    ["/", " ", "\u{e9}", "\u{202e}"]
        .iter()
        .map(|before| {
            let written = format!("http://127.0.0.1:1/p{before}{KEY}");
            let stored = RegistryRoot::parse(&written).unwrap().as_str().to_string();
            (written, stored)
        })
        .collect()
}

/// R010, R011, R-AUTH-020 and R-AUTH-021, and doctor's line for each, name the registry's root through the door: a key
/// in it is masked, right after `/` or after an escape, as written or as the store keeps it.
#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn every_credential_refusal_and_health_line_masks_a_key_in_its_root() {
    use specforge_registry_client::credential_health::credential_health;
    let entries = [
        serde_json::json!({"token_env": "SPECFORGE_RR8_UNSET_VARIABLE"}),
        serde_json::json!({"token_file": "/nonexistent/specforge-rr8-token"}),
        serde_json::json!({"token": "t", "expires_at": "2020-01-01T00:00:00Z"}),
        serde_json::json!({}),
    ];
    for (written, stored) in key_roots() {
        for entry in &entries {
            let dir = TempDir::new().unwrap();
            let store =
                serde_json::json!({"format_version": 2, "registries": {stored.clone(): entry}});
            std::fs::write(dir.path().join("credentials.json"), store.to_string()).unwrap();

            let read = CredentialStore::read(dir.path()).unwrap();
            for asked in [&written, &stored] {
                let refusal = read
                    .credential(&RegistryRoot::parse(asked).unwrap())
                    .unwrap_err();
                let shown = format!(
                    "{} {}",
                    refusal.message.as_str(),
                    refusal.suggestion.as_deref().unwrap_or_default()
                );
                assert!(
                    !shown.contains(MARK) && shown.contains("‹masked›"),
                    "{asked:?} {entry}: {shown}"
                );
            }
            let health = credential_health(
                dir.path(),
                &dir.path().join("signing-key.json"),
                chrono::Utc::now(),
            );
            assert_eq!(health.lines.len(), 1, "{health:?}");
            assert!(
                !health.lines[0].text.contains(MARK) && health.lines[0].text.contains("‹masked›"),
                "{stored:?} {entry}: {health:?}"
            );
        }
    }
}

/// An unreadable store is R012 naming the member at fault, never a key, a root or an entry of the file: serde's own
/// text would quote one with Rust's escapes, and a key may hold a credential.
#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn an_unreadable_store_quotes_none_of_its_text() {
    for store in [
        format!(
            r#"{{"format_version": 2, "registries": {{"https://u:{KEY}@h.invalid": {{"token": "t"}}}}}}"#
        ),
        format!(
            r#"{{"format_version": 2, "registries": {{"http://127.0.0.1:1/p\n{KEY}": {{"token": "t"}}}}}}"#
        ),
        format!(r#"{{"format_version": 2, "registries": "x\n{KEY}"}}"#),
        format!(r#"{{"format_version": 2, "registries": {{"{KEY}": {{"token": "t"}}}}}}"#),
        format!(r#"{{"format_version": 2, "registries": {{"http://127.0.0.1:1/{KEY}": 7}}}}"#),
        r#"{"format_version": 2, "registries": {"https://h.invalid": {"token": "t"},}}"#
            .to_string(),
    ] {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("credentials.json"), &store).unwrap();
        let refusal = CredentialStore::read(dir.path()).unwrap_err();
        assert_eq!(refusal.code, "R012");
        assert!(
            refusal
                .message
                .as_str()
                .starts_with("invalid credentials file format: ")
                && !refusal.message.as_str().contains(MARK),
            "{store}: {}",
            refusal.message.as_str()
        );
    }
}
