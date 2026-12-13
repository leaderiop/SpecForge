use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use specforge_common::credential_shape::redacted_printable;
use specforge_common::{Diagnostic, codes};

use specforge_registry_wire::{RegistryRoot, Timestamp, sha256_hex};

use super::registry_config::{RegistryCredential, kind};

/// The user's credentials: `credentials.json` in one directory, keyed by the registry root each
/// credential was kept for (ADR 0178). The alias is a project's word for a registry, never a key.
///
/// The file is `{"format_version": 2, "registries": {<root>: <entry>}}`. The marker is what only this build writes: a
/// store without it (written by an older binary, whose keys may hold a credential glued to the word before it) or with
/// another value is refused whole (R012), and so is a key this build would not write back unchanged (each root as the
/// `url` crate writes it, without a trailing `/`). A store written by hand carries the marker too. Nothing older is
/// read or migrated: the remedy is to delete the file and log in again.
#[derive(Debug, Clone)]
pub struct CredentialStore {
    /// Where it was read from; the secrets `login --token` keeps live beside it.
    dir: PathBuf,
    pub registries: HashMap<RegistryRoot, CredentialEntry>,
}

/// The format marker's value: what `credentials.json`'s `format_version` holds in every store this build writes, and
/// the only value it reads. A store without it is from before it (ADR 0178 as amended).
const FORMAT_VERSION: u64 = 2;

/// `credentials.json` as this build writes it: the format marker, then the registries.
#[derive(Serialize)]
struct Written<'a> {
    format_version: u64,
    registries: &'a HashMap<RegistryRoot, CredentialEntry>,
}

/// One registry's entry in `credentials.json`: where its token comes from. Never in `specforge.json`.
///
/// Untagged: the variants with a required key come first, so `{"token_env": ...}` is a reference
/// and not a `Token` whose every field has a default.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CredentialEntry {
    /// The value of an environment variable (`login --token-env VAR`).
    EnvVar { token_env: String },
    /// The trimmed content of a file (`login --token-file PATH`).
    File { token_file: PathBuf },
    /// The secret `specforge login --token` stored: a 0600 file under `<dir>/secrets/`; `token`
    /// holds a plaintext token only in a file written by hand (or by a test).
    Token {
        /// The raw token. Empty when the secret lives in the secrets file.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        token: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        expires_at: Option<Timestamp>,
    },
}

/// What `login --token-env` / `--token-file` keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenReference {
    Env(String),
    File(PathBuf),
}

/// Whether the user file at `path` is there and another user could have written it (ADR 0178): it counts as missing,
/// since what it holds may be theirs. Never on Windows, which has no such mode to read.
pub(crate) fn foreign(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| specforge_common::fresh::not_private(&meta).is_some())
}

/// The registries of a credentials file's text `content`: each key a registry root as this build writes it, each entry
/// where its token comes from. Why it is none, as a sentence that quotes no key, root or entry of the file (a key may
/// hold a credential): serde's JSON reader quotes no text of the file when it is not JSON, and the rest is read member
/// by member, each fault named by the member it is in.
fn read_store(content: &str) -> Result<HashMap<RegistryRoot, CredentialEntry>, String> {
    use serde_json::Value;
    let file: Value = serde_json::from_str(content).map_err(|e| e.to_string())?;
    let Value::Object(members) = &file else {
        return Err(format!("it must be an object, not {}", kind(&file)));
    };
    // Refused before any key is read: an older binary kept a root's url-crate text, which can glue a key to the word
    // before it, and no shape rule tells that from a path segment.
    if members.get("format_version") != Some(&Value::from(FORMAT_VERSION)) {
        return Err(format!(
            "it carries no \"format_version\": {FORMAT_VERSION}, so this specforge did not write it (an older one may have)"
        ));
    }
    let registries = match members.get("registries") {
        Some(Value::Object(registries)) => registries,
        None => {
            return Err("\"registries\" is missing: it is an object of registry roots".to_string());
        }
        Some(other) => {
            return Err(format!(
                "\"registries\" must be an object, not {}",
                kind(other)
            ));
        }
    };
    let mut read = HashMap::new();
    for (key, entry) in registries {
        let root = RegistryRoot::parse(key)
            .ok()
            .filter(|root| root.as_str() == key)
            .ok_or_else(|| {
                "a key of \"registries\" is not a registry root as this specforge writes it"
                    .to_string()
            })?;
        let entry = CredentialEntry::deserialize(entry).map_err(|_| {
            "an entry of \"registries\" is no token source: \"token_env\", \"token_file\" or \"token\" (and \"expires_at\")"
                .to_string()
        })?;
        read.insert(root, entry);
    }
    Ok(read)
}

impl CredentialStore {
    /// An empty store whose files live in `dir`.
    pub fn empty(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            registries: HashMap::new(),
        }
    }

    /// `<dir>/credentials.json`, or an empty store when there is none or another user could have written it. R012 when
    /// it can't be read or parsed, carries no format marker or another one (every store an older binary wrote, a file
    /// keyed by aliases from before ADR 0178 among them), or holds a key this build would not write back unchanged.
    pub fn read(dir: &Path) -> Result<Self, Diagnostic> {
        let path = dir.join(CREDENTIALS_FILE);
        if !path.exists() || foreign(&path) {
            return Ok(Self::empty(dir));
        }

        let content = std::fs::read_to_string(&path).map_err(|e| {
            Diagnostic::new(
                codes::R012,
                format!("failed to read credentials file: {}", e),
            )
            .with_suggestion(format!("check permissions on '{}'", path.display()))
        })?;

        // Read member by member, never through serde's own error, which quotes a key or a value of the file (a root, a
        // variable's name) with Rust's `{:?}` escapes: each sentence names only the member at fault, and still goes
        // through the door.
        let registries = read_store(&content).map_err(|why| {
            Diagnostic::new(
                codes::R012,
                redacted_printable(&format!("invalid credentials file format: {why}")),
            )
            .with_suggestion(format!(
                "delete '{}' and run `specforge login` again",
                path.display()
            ))
        })?;
        let store = Self {
            dir: dir.to_path_buf(),
            registries,
        };
        Ok(store)
    }

    /// Written whole to `<dir>/credentials.json`, 0600, with the format marker. R013.
    pub fn write(&self) -> Result<(), Diagnostic> {
        let path = self.dir.join(CREDENTIALS_FILE);
        let written = Written {
            format_version: FORMAT_VERSION,
            registries: &self.registries,
        };
        let json = serde_json::to_string_pretty(&written).map_err(|e| {
            Diagnostic::new(
                codes::R013,
                format!("failed to serialize credentials: {}", e),
            )
        })?;

        specforge_common::fresh::replace_private(&path, json.as_bytes()).map_err(|e| {
            Diagnostic::new(
                codes::R013,
                format!("failed to write credentials file: {}", e),
            )
            .with_suggestion(format!("check write permissions on '{}'", path.display()))
        })?;
        Ok(())
    }

    /// The credential the user keeps for `registry`, resolved: `None` when there is no entry. Refused:
    /// R-AUTH-020 (the stored token expired), R-AUTH-021 (the kept secret is missing or unreadable), R010 (the
    /// variable is unset or blank), R011 (the file can't be read, or is empty). Each refusal's
    /// suggestion names `specforge login --registry <alias>`.
    pub fn credential(
        &self,
        registry: &RegistryRoot,
    ) -> Result<Option<RegistryCredential>, Diagnostic> {
        let Some(entry) = self.registries.get(registry) else {
            return Ok(None);
        };
        // Each sentence is built from the store's raw text (the root as written, a variable's name, a file's path) and
        // written through the door: masked, then escaped.
        let root = registry.written();
        let relogin = || {
            redacted_printable(&format!(
                "run: specforge login --registry <alias> --token <NEW_TOKEN> (for {root})"
            ))
        };
        let token = match entry {
            CredentialEntry::EnvVar { token_env } => match std::env::var(token_env) {
                Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
                _ => {
                    return Err(Diagnostic::new(
                        codes::R010,
                        redacted_printable(&format!(
                            "environment variable '{token_env}' is not set for registry '{root}'"
                        )),
                    )
                    .with_suggestion(redacted_printable(&format!(
                        "set it (export {token_env}=<token>), or log in again with `specforge login --registry <alias>`"
                    ))));
                }
            },
            CredentialEntry::File { token_file } => match std::fs::read_to_string(token_file) {
                Ok(text) if !text.trim().is_empty() => text.trim().to_string(),
                Ok(_) => {
                    return Err(Diagnostic::new(
                        codes::R011,
                        redacted_printable(&format!(
                            "token file '{}' for registry '{root}' is empty",
                            token_file.display()
                        )),
                    )
                    .with_suggestion(
                        "put the token in the file, or log in again with `specforge login --registry <alias>`",
                    ));
                }
                Err(e) => {
                    return Err(Diagnostic::new(
                        codes::R011,
                        redacted_printable(&format!(
                            "cannot read token file '{}' for registry '{root}': {e}",
                            token_file.display()
                        )),
                    )
                    .with_suggestion(
                        "check that the file exists and is readable, or log in again with `specforge login --registry <alias>`",
                    ));
                }
            },
            CredentialEntry::Token { token, expires_at } => {
                // Expiry is known metadata: a clear re-login error beats a
                // cryptic 401 from the server later.
                if let Some(expires_at) = expires_at.filter(|e| e.is_past(chrono::Utc::now())) {
                    return Err(Diagnostic::new(
                        codes::R_AUTH_020,
                        redacted_printable(&format!(
                            "stored token for registry '{root}' expired at {expires_at}"
                        )),
                    )
                    .with_suggestion(relogin()));
                }
                if !token.is_empty() {
                    // A plaintext entry written by hand.
                    token.clone()
                } else {
                    // The secret `login --token` kept: a file, or one that is gone or corrupt.
                    match self.read_secret(registry) {
                        Ok(Some(secret)) if !secret.is_empty() => secret,
                        Ok(_) => {
                            return Err(Diagnostic::new(
                                codes::R_AUTH_021,
                                redacted_printable(&format!(
                                    "the secret kept for registry '{root}' is missing or unreadable"
                                )),
                            )
                            .with_suggestion(relogin()));
                        }
                        Err(message) => {
                            return Err(Diagnostic::new(codes::R_AUTH_021, message)
                                .with_suggestion(relogin()));
                        }
                    }
                }
            }
        };
        Ok(Some(RegistryCredential::new(registry.clone(), token)))
    }

    /// Keep `root`'s token as a reference to `source` (no secret is stored).
    pub fn keep_reference(&mut self, root: RegistryRoot, source: TokenReference) {
        let entry = match source {
            TokenReference::Env(token_env) => CredentialEntry::EnvVar { token_env },
            TokenReference::File(token_file) => CredentialEntry::File { token_file },
        };
        self.registries.insert(root, entry);
    }

    /// Store a login: the secret goes to a 0600 file under `<dir>/secrets/`, the entry keeps only its
    /// expiry. Any legacy plaintext entry for `root` is replaced.
    pub fn keep_secret(
        &mut self,
        root: RegistryRoot,
        token: String,
        expires_at: Option<Timestamp>,
    ) -> Result<(), String> {
        let path = self.secret_path(&root);
        let json = serde_json::to_string(&Stored {
            secret: token.clone(),
        })
        .map_err(|e| format!("failed to serialize secret: {}", e))?;
        specforge_common::fresh::replace_private(&path, json.as_bytes())
            .map_err(|e| format!("failed to write {}: {}", path.display(), e))?;
        self.registries.insert(
            root,
            CredentialEntry::Token {
                token: String::new(),
                expires_at,
            },
        );
        Ok(())
    }

    /// Drop the entry for `root`. The caller writes the store, then calls [`Self::forget_secret`]: a
    /// failed write never leaves an entry whose secret is gone.
    pub fn forget(&mut self, root: &RegistryRoot) -> bool {
        self.registries.remove(root).is_some()
    }

    /// Delete the secret kept for `root` (best-effort).
    pub fn forget_secret(&self, root: &RegistryRoot) {
        let _ = std::fs::remove_file(self.secret_path(root));
    }

    /// `<dir>/secrets/<first 16 hex of SHA-256 of the root>.json`: a root is not a file name.
    fn secret_path(&self, root: &RegistryRoot) -> PathBuf {
        let id = sha256_hex(root.as_str().as_bytes());
        self.dir.join("secrets").join(format!("{}.json", &id[..16]))
    }

    /// `Ok(None)` = no secret kept for `root`.
    fn read_secret(&self, root: &RegistryRoot) -> Result<Option<String>, String> {
        let path = self.secret_path(root);
        let Ok(content) = std::fs::read_to_string(&path) else {
            return Ok(None);
        };
        serde_json::from_str::<Stored>(&content)
            .map(|stored| Some(stored.secret))
            // The parse error is not shown: serde_json echoes a wrong-shaped value, which is the token.
            .map_err(|_| format!("corrupt secret file {}", path.display()))
    }
}

/// The JSON a kept secret is stored as.
#[derive(Serialize, Deserialize)]
struct Stored {
    secret: String,
}

/// The credential store's file in the user's directory.
pub const CREDENTIALS_FILE: &str = "credentials.json";

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> RegistryRoot {
        RegistryRoot::parse(&format!("https://{name}.invalid")).unwrap()
    }

    #[test]
    fn a_kept_secret_is_a_0600_file_beside_the_store() {
        let dir = tempfile::tempdir().unwrap();

        let mut store = CredentialStore::empty(dir.path());
        store
            .keep_secret(
                root("default"),
                "sfr_super_secret".to_string(),
                Some(Timestamp::parse("2027-01-01T00:00:00+00:00").unwrap()),
            )
            .unwrap();
        store.write().unwrap();

        // The store on disk must not contain the token.
        let on_disk = std::fs::read_to_string(dir.path().join(CREDENTIALS_FILE)).unwrap();
        assert!(
            !on_disk.contains("sfr_super_secret"),
            "plaintext token leaked to file"
        );

        // The store reconstructs the credential from the secret file.
        let loaded = CredentialStore::read(dir.path()).unwrap();
        let cred = loaded.credential(&root("default")).unwrap().unwrap();
        assert_eq!(cred.token(), "sfr_super_secret");

        let secret = loaded.secret_path(&root("default"));
        assert!(secret.starts_with(dir.path().join("secrets")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&secret).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "a secret file must be 0600");
            let dir_mode = std::fs::metadata(secret.parent().unwrap())
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(
                dir_mode & 0o777,
                0o700,
                "the secrets directory must be 0700"
            );
        }
        assert!(
            !secret.with_extension("json.tmp").exists(),
            "no temp file is left"
        );

        // A corrupt secret file is named, never quoted: serde would echo a wrong-shaped value.
        std::fs::write(&secret, "\"sfr_super_secret\"").unwrap();
        let refusal = loaded.credential(&root("default")).unwrap_err();
        assert!(!refusal.message.contains("sfr_super_secret"));

        loaded.forget_secret(&root("default"));
        assert!(!secret.exists());
    }

    #[test]
    fn expired_token_is_refused_with_relogin_hint() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = CredentialStore::empty(dir.path());
        store
            .keep_secret(
                root("default"),
                "sfr_old".to_string(),
                Some(Timestamp::parse("2020-01-01T00:00:00+00:00").unwrap()),
            )
            .unwrap();

        let err = store.credential(&root("default")).unwrap_err();
        assert_eq!(err.code, "R-AUTH-020");
        assert!(err.message.contains("expired"));
        assert!(
            err.suggestion
                .unwrap_or_default()
                .contains("specforge login")
        );
    }

    #[test]
    fn a_reference_entry_is_not_read_as_a_stored_token() {
        let registries = read_store(
            r#"{"format_version":2,"registries":{"https://a.invalid":{"token_env":"X"},"https://b.invalid":{"token_file":"/t"}}}"#,
        )
        .unwrap();
        assert!(matches!(
            registries[&root("a")],
            CredentialEntry::EnvVar { .. }
        ));
        assert!(matches!(
            registries[&root("b")],
            CredentialEntry::File { .. }
        ));
    }

    #[test]
    fn legacy_plaintext_entries_still_resolve() {
        let mut store = CredentialStore::empty("unused");
        store.registries.insert(
            root("default"),
            CredentialEntry::Token {
                token: "sfr_legacy".to_string(),
                expires_at: None,
            },
        );
        let cred = store.credential(&root("default")).unwrap().unwrap();
        assert_eq!(cred.token(), "sfr_legacy");
        assert_eq!(cred.root, root("default"));
    }
}
