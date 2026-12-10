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
        r#"{"registries":{"main":{"token_env":"X"}}}"#,
    )
    .unwrap();

    let error = CredentialStore::read(dir.path()).unwrap_err();

    assert_eq!(error.code, "R012");
    assert!(error.message.contains("main"), "{}", error.message);
}

#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn a_credentials_debug_never_shows_its_token() {
    let credential = RegistryCredential::new(root("a"), "secret-token-value");
    let shown = format!("{credential:?}");
    assert!(shown.contains("****"), "{shown}");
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
/// each as the user wrote it and as the `url` crate writes it (what a login keeps in the store).
fn key_roots() -> Vec<String> {
    let mut roots = Vec::new();
    for before in ["/", " ", "\u{e9}", "\u{202e}"] {
        let written = format!("http://127.0.0.1:1/p{before}{KEY}");
        roots.push(RegistryRoot::parse(&written).unwrap().as_str().to_string());
        roots.push(written);
    }
    roots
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
    for root in key_roots() {
        for entry in &entries {
            let dir = TempDir::new().unwrap();
            let store = serde_json::json!({"registries": {root.clone(): entry}});
            std::fs::write(dir.path().join("credentials.json"), store.to_string()).unwrap();

            let read = CredentialStore::read(dir.path()).unwrap();
            let refusal = read
                .credential(&RegistryRoot::parse(&root).unwrap())
                .unwrap_err();
            let shown = format!(
                "{} {}",
                refusal.message.as_str(),
                refusal.suggestion.as_deref().unwrap_or_default()
            );
            assert!(
                !shown.contains(MARK) && shown.contains("****"),
                "{root:?} {entry}: {shown}"
            );

            let health = credential_health(
                dir.path(),
                &dir.path().join("signing-key.json"),
                chrono::Utc::now(),
            );
            assert_eq!(health.lines.len(), 1, "{health:?}");
            assert!(
                !health.lines[0].text.contains(MARK) && health.lines[0].text.contains("****"),
                "{root:?} {entry}: {health:?}"
            );
        }
    }
}

/// An unreadable store is R012 naming the key or the member at fault, masked on its raw text, then escaped: serde's own
/// text would quote a key or a value of the file (a root holding a key) with Rust's escapes, before any door.
#[specforge_test_macros::test(requirement = "FEATURE-110")]
fn an_unreadable_store_quotes_none_of_its_text() {
    for store in [
        format!(r#"{{"registries": {{"https://u:{KEY}@h.invalid": {{"token": "t"}}}}}}"#),
        format!(r#"{{"registries": {{"http://127.0.0.1:1/p\n{KEY}": {{"token": "t"}}}}}}"#),
        format!(r#"{{"registries": "x\n{KEY}"}}"#),
        format!(r#"{{"registries": {{"{KEY}": {{"token": "t"}}}}}}"#),
        r#"{"registries": {"https://h.invalid": {"token": "t"},}}"#.to_string(),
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
