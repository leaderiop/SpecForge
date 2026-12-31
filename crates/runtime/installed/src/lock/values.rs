//! How the lock reads the values of an entry: each field is parsed where the lock is read, so a
//! refused one makes the whole lock unreadable (E033) and nothing downstream re-judges its text
//! (ADR 0243).

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use specforge_common::remedy::holds_unprintable;
use specforge_package::{Sha256, Version};
use specforge_protocol_types::PeerDependency;

/// `version` as the lock reads it: a SemVer version, the error naming the field.
pub(super) fn version<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Version, D::Error> {
    let text = String::deserialize(deserializer)?;
    Version::parse(&text).map_err(|why| {
        serde::de::Error::custom(format!(
            "version '{}' is not a SemVer version: {why}",
            specforge_common::remedy::printable(&text)
        ))
    })
}

/// `wasm_hash` as the lock reads it: a lowercase SHA-256, the error naming the field.
pub(super) fn wasm_hash<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Sha256, D::Error> {
    let text = String::deserialize(deserializer)?;
    Sha256::parse(&text).map_err(|why| serde::de::Error::custom(format!("wasm_hash {why}")))
}

/// Whether `specforge.lock` can record `peers`: each name and range holds no character a terminal acts
/// on. The reason, naming the peer, when not. The grammar of a name or a range is the peer rule's to
/// report (ADR 0041), not the lock's.
pub fn recordable_peers(peers: &[PeerDependency]) -> Result<(), String> {
    for peer in peers {
        for (what, text) in [("name", &peer.name), ("range", &peer.version)] {
            if holds_unprintable(text) {
                return Err(format!(
                    "peer \"{}\" has a {what} holding a character a terminal acts on",
                    peer.name
                ));
            }
        }
    }
    Ok(())
}

/// `peer_dependencies` as the lock reads them: each peer's name and range printable.
pub(super) fn peers<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<PeerDependency>, D::Error> {
    let peers = Vec::<PeerDependency>::deserialize(deserializer)?;
    recordable_peers(&peers).map_err(serde::de::Error::custom)?;
    Ok(peers)
}

/// A publisher key id as `specforge.lock` records it: 16 lowercase hex characters, the first 16 of
/// the SHA-256 of an Ed25519 public key (`specforge_registry_wire::signature::key_id`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyId(String);

impl KeyId {
    /// `text` as a key id; the reason when it is not 16 lowercase hex characters.
    pub fn parse(text: &str) -> Result<KeyId, String> {
        let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
        if text.len() == 16 && text.chars().all(hex) {
            Ok(KeyId(text.to_string()))
        } else {
            Err(format!(
                "\"{text}\" is not a publisher key id (16 lowercase hex characters)"
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for KeyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for KeyId {
    type Err = String;

    fn from_str(text: &str) -> Result<KeyId, String> {
        KeyId::parse(text)
    }
}

impl Serialize for KeyId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for KeyId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        KeyId::parse(&text).map_err(|why| serde::de::Error::custom(format!("key_id {why}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Holder {
        #[serde(deserialize_with = "version")]
        version: Version,
    }

    #[test]
    fn a_lock_version_is_read_as_semver() {
        let read =
            |text: &str| serde_json::from_value::<Holder>(serde_json::json!({"version": text}));

        assert_eq!(
            read("2.0.0-beta.1").unwrap().version,
            Version::parse("2.0.0-beta.1").unwrap()
        );
        for text in ["", "1.0", "latest", "v1.0.0", "0.1.x", "0.1.0\u{1b}[2J"] {
            let why = read(text).err().unwrap().to_string();
            assert!(why.starts_with("version "), "{text:?}: {why}");
            assert!(why.contains("is not a SemVer version"), "{text:?}: {why}");
        }
    }

    #[test]
    fn a_key_id_is_16_lowercase_hex_characters() {
        assert_eq!(
            KeyId::parse("6d656d6f72792d6b").unwrap().as_str(),
            "6d656d6f72792d6b"
        );
        for text in [
            "",
            "k",
            "in-memory",
            "ABCDEF0123456789",
            "abcdef012345678",
            "abcdef01234567890",
        ] {
            let why = KeyId::parse(text).unwrap_err();
            assert!(why.contains("not a publisher key id"), "{text:?}: {why}");
        }
    }

    #[test]
    fn a_key_id_reads_and_writes_as_its_text() {
        let key = KeyId::parse("6d656d6f72792d6b").unwrap();
        let text = serde_json::to_string(&key).unwrap();
        assert_eq!(text, "\"6d656d6f72792d6b\"");
        assert_eq!(serde_json::from_str::<KeyId>(&text).unwrap(), key);
        let why = serde_json::from_str::<KeyId>("\"nope\"")
            .unwrap_err()
            .to_string();
        assert!(why.starts_with("key_id "), "{why}");
    }

    #[test]
    fn a_recorded_peer_is_printable_text() {
        let peer = |name: &str, version: &str| PeerDependency {
            name: name.to_string(),
            version: version.to_string(),
            optional: false,
        };

        assert!(recordable_peers(&[peer("@x/y", "^1.0"), peer("z", ">=2")]).is_ok());
        for refused in [
            peer("@x/y\u{1b}[2J", "^1"),
            peer("@x/y", "^1\u{7}"),
            peer("@x/y\u{2066}", "^1"),
            peer("@x/y", "^1\u{202e}"),
        ] {
            let why = recordable_peers(&[refused]).unwrap_err();
            assert!(why.contains("a character a terminal acts on"), "{why}");
        }
    }
}
