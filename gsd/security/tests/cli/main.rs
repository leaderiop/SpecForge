//! Black-box tests: the `specforge` binary on projects that load `@gsd/core` and `@gsd/security` together (ADR gsd/0002).
//! The harness is core's.

#[allow(
    dead_code,
    reason = "core's harness serves every extension; each test crate uses part of it"
)]
#[path = "../../../core/tests/cli/harness.rs"]
mod harness;

#[allow(
    dead_code,
    reason = "core's hook helpers serve every extension; each test crate uses part of them"
)]
#[path = "../../../core/tests/cli/hooks_support.rs"]
mod hooks_support;

#[path = "../../../core/tests/common/accounted.rs"]
mod accounted;
#[path = "../../../core/tests/common/ledger.rs"]
mod ledger;
#[path = "../../../core/tests/common/markdown_writes.rs"]
mod markdown_writes;
#[path = "../../../core/tests/common/planning_names.rs"]
mod planning_names;

mod ab_seeds;
mod accept;
mod advisory;
mod compute;
mod core_calls;
mod fresh_vault;
mod gate;
mod hooks;
mod injection;
mod install;
mod mitigation;
mod model;
mod parity_scenario;
mod parity_vault_init;
mod prompt;
mod record;
mod rejudge_scope;
mod settings;
mod stale_truths;
mod threat_ids;
mod verdict_freshness;

use specforge_extension_sdk::testing::MockHost;

/// The judged rules the harness knows: each extension's book (`harness::Book`).
pub static BOOKS: &[harness::Book] = &[
    harness::Book::CORE,
    harness::Book {
        extension: "@gsd/security",
        namespace: "gsd.security",
        table: gsd_security::judged::JUDGED,
        command: "record-security-verdict",
        kinds: security_kinds,
        // every judged rule of the extension is a warning
        is_error: |_| false,
    },
];

fn security_kinds() -> serde_json::Value {
    let host = MockHost::new(gsd_security::build());
    let text = host.describe_json("entities").expect("the entities");
    serde_json::from_str(&text).expect("describe answers JSON")
}

/// A project that loads both extensions: core's `empty` project plus `@gsd/security` from `GSD_SECURITY_WASM`.
fn both() -> harness::Project {
    harness::project("empty").with_extension("@gsd/security", "GSD_SECURITY_WASM")
}

#[test]
fn both_extensions_load() {
    let p = both();
    let listed = p.run(&["extensions"]);
    assert!(
        listed.all().contains("@gsd/core") && listed.all().contains("@gsd/security"),
        "extensions: {}",
        listed.all()
    );
    let check = p.run(&["check"]);
    assert_eq!(check.code, 0, "check: {}", check.all());
    for code in ["E027", "E026", "W021"] {
        assert!(!check.all().contains(code), "{code}: {}", check.all());
    }
}

#[test]
fn the_handshake_tracks_its_tracked_release() {
    let host = MockHost::new(gsd_security::build());
    let handshake: serde_json::Value =
        serde_json::from_str(&host.handshake_json()).expect("the handshake is JSON");
    assert_eq!(handshake["name"], "@gsd/security");
    assert_eq!(handshake["ext_short"], "gsd");
    assert_eq!(handshake["version"], "1.0.0");
    assert_eq!(
        handshake["keywords"],
        serde_json::json!([format!("tracks:{}", gsd_security::TRACKS)])
    );
    let peer = &handshake["peer_dependencies"][0];
    assert_eq!(peer["name"], "@gsd/core");
    assert_eq!(peer["version"], "^1.1.0");
}
