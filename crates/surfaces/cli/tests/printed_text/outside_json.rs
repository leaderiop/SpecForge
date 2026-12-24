//! JSON another program wrote is read through `specforge_common::written_json` (D-34(12), D-35(10)): serde_json's own
//! reader takes an object whose first member is named `$serde_json::private::RawValue` for the JSON that member's text
//! spells, so a `serde_json::Value` read with it can hold what nobody wrote. Each other call of serde_json's reader in
//! a host crate is named here, with why it holds no such value.

use std::collections::BTreeMap;

use specforge_repo_root::repo_root;

use super::lexed::{Lexed, test_only};
use super::sources;

/// What a guest is built from: its input is the host's own document, and it is built before the host.
const OUTSIDE: &[&str] = &[
    "leaf/protocol-types/",
    "leaf/checks-kit/",
    "runtime/extension-sdk",
    "runtime/checks-kit/",
];

const READERS: &[&str] = &[
    "serde_json::from_str",
    "serde_json::from_slice",
    "serde_json::from_reader",
    "serde_json::from_value",
    "serde_json::Deserializer::",
];

/// Each file that calls serde_json's reader itself, how many times, and why that is safe.
const OWN: &[(&str, usize, &str)] = &[
    ("adapters/hosts/src/json_merge.rs", 1, "one string"),
    (
        "adapters/ops-registry/src/lib.rs",
        1,
        "what `written_json::declared` let through",
    ),
    (
        "adapters/registry-client/src/credentials.rs",
        1,
        "its type holds no `Value`",
    ),
    (
        "adapters/registry-client/src/signing.rs",
        1,
        "its type holds no `Value`",
    ),
    (
        "adapters/registry-client/src/trust.rs",
        1,
        "its type holds no `Value`",
    ),
    (
        "adapters/registry-wire/src/reply.rs",
        2,
        "the wire's types hold no `Value`",
    ),
    (
        "adapters/registry-wire/src/signature.rs",
        1,
        "its type holds no `Value`",
    ),
    (
        "app/ops/src/authoring/apply/hand.rs",
        1,
        "the host's own export",
    ),
    (
        "app/ops/src/authoring/apply/lower.rs",
        1,
        "an edit's `Input` holds no `Value`",
    ),
    (
        "app/ops/src/consent.rs",
        1,
        "read by `ordinary` first; its type holds no `Value`",
    ),
    (
        "app/ops/src/read/infer/manifest.rs",
        1,
        "its one `Value` member is read by `ordinary_members`",
    ),
    (
        "app/ops/src/read/schema.rs",
        1,
        "the schema this binary ships",
    ),
    (
        "app/ops/src/schema_version/diff/bumps.rs",
        1,
        "SpecForge's own file",
    ),
    (
        "app/ops/src/schema_version/mod.rs",
        1,
        "SpecForge's own file",
    ),
    (
        "app/ops/src/verbs/http.rs",
        1,
        "its one `Value` member is read by `ordinary_member`",
    ),
    ("app/ops/src/verbs/run.rs", 1, "its type holds no `Value`"),
    (
        "kernel/common/src/config_schema.rs",
        1,
        "the schema this binary ships",
    ),
    ("kernel/common/src/project.rs", 1, "an object's keys"),
    ("kernel/common/src/remedy.rs", 1, "one string"),
    (
        "kernel/common/src/remedy/data.rs",
        1,
        "read for whether it is JSON",
    ),
    ("kernel/common/src/written_json.rs", 4, "the door itself"),
    ("kernel/effects/src/journal.rs", 1, "SpecForge's own file"),
    ("kernel/source/src/cache.rs", 1, "SpecForge's own file"),
    (
        "pipeline/migrate/src/lib.rs",
        1,
        "its type holds no `Value`",
    ),
    (
        "pipeline/registry/src/compilation/candidates.rs",
        1,
        "its type holds no `Value`",
    ),
    (
        "runtime/installed/src/lock.rs",
        1,
        "its type holds no `Value`",
    ),
    (
        "runtime/wasm/src/calls.rs",
        4,
        "a guest's answer as the protocol's type, whose own members hold what the guest's text spells",
    ),
    (
        "runtime/wasm/src/ports/record.rs",
        1,
        "its type holds no `Value`",
    ),
    ("session/project/src/baseline.rs", 1, "SpecForge's own file"),
    ("session/project/src/facts.rs", 1, "SpecForge's own file"),
    (
        "session/project/src/facts/stale.rs",
        3,
        "SpecForge's own file",
    ),
    ("session/project/src/journal.rs", 1, "SpecForge's own file"),
    (
        "session/project/src/report.rs",
        1,
        "its type holds no `Value`",
    ),
    ("session/project/src/settings.rs", 1, "one string"),
    (
        "session/project/src/values/cache.rs",
        1,
        "its one `Value` member is read by `ordinary_member`",
    ),
    (
        "session/project/src/values/network.rs",
        1,
        "its type holds no `Value`",
    ),
    (
        "surfaces/cli/src/edit.rs",
        1,
        "an edit's `Input` holds no `Value`",
    ),
    (
        "surfaces/cli/src/extension_command.rs",
        1,
        "the host's own diagnostics",
    ),
    (
        "surfaces/cli/src/new.rs",
        1,
        "an edit's `Input` holds no `Value`",
    ),
    (
        "surfaces/lsp/src/answers.rs",
        1,
        "its type holds no `Value`",
    ),
    ("surfaces/lsp/src/display.rs", 1, "the server's own answer"),
    ("surfaces/lsp/src/views.rs", 2, "the host's own export"),
    (
        "surfaces/mcp/src/extension_dispatch.rs",
        1,
        "a guest's answer as the protocol's type, whose own members hold what the guest's text spells",
    ),
    (
        "surfaces/mcp/src/tools/query.rs",
        1,
        "the host's own export",
    ),
    (
        "surfaces/registry-server/src/db.rs",
        1,
        "a stored declaration, asked for its categories",
    ),
    (
        "surfaces/registry-server/src/handlers/write.rs",
        1,
        "stored as the text it was sent as; the client that reads it back refuses the name",
    ),
];

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn another_program_s_json_is_read_through_one_door() {
    let crates = repo_root().join("crates");
    let mut files = Vec::new();
    sources(&crates, &mut files);
    let texts: BTreeMap<String, String> = files
        .iter()
        .map(|file| {
            let name = file.strip_prefix(&crates).unwrap().to_string_lossy();
            let name = name.replace('\\', "/");
            (name, std::fs::read_to_string(file).unwrap())
        })
        .filter(|(name, _)| name.contains("/src/") && !OUTSIDE.iter().any(|o| name.starts_with(o)))
        .collect();
    assert!(texts.len() > 300, "{}", texts.len());
    let tests = test_only(&texts);
    let found: BTreeMap<&str, usize> = texts
        .iter()
        .filter(|(name, _)| !tests.contains(*name))
        .map(|(name, text)| {
            let code = Lexed::of(text).production();
            let calls = READERS.iter().map(|reader| code.matches(reader).count());
            (name.as_str(), calls.sum())
        })
        .filter(|(_, count)| *count > 0)
        .collect();
    let own: BTreeMap<&str, usize> = OWN.iter().map(|(name, count, _)| (*name, *count)).collect();
    assert_eq!(
        found, own,
        "read it with `specforge_common::written_json::ordinary`, or say in OWN why it holds no other program's value"
    );
}
