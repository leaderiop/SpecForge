//! What `@gsd/core` declares, pinned through the SDK's runtime-free `MockHost`.

mod common;

use common::{describe, field_of};
use gsd_core::build;
use specforge_extension_sdk::testing::MockHost;

#[test]
fn the_handshake_names_gsd_core_and_its_tracked_release() {
    let host = MockHost::new(build());
    let handshake: serde_json::Value =
        serde_json::from_str(&host.handshake_json()).expect("the handshake is JSON");
    assert_eq!(handshake["name"], "@gsd/core");
    assert_eq!(handshake["ext_short"], "gsd");
    assert_eq!(handshake["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        handshake["keywords"],
        serde_json::json!([format!("tracks:{}", gsd_core::TRACKS)])
    );
}

/// `@code/core`'s test facts are read by the requirement thread and E501's truth input (ADR 0371 D5), and a project
/// works without them: the peer is optional, so `specforge add @gsd/core` does not enable it and a project without it
/// is no W021. A path field needs `@specforge/checks`, a required peer.
#[test]
fn the_handshake_names_code_core_as_an_optional_peer() {
    let host = MockHost::new(build());
    let handshake: serde_json::Value =
        serde_json::from_str(&host.handshake_json()).expect("the handshake is JSON");
    assert_eq!(
        handshake["peer_dependencies"],
        serde_json::json!([
            {"name": "@code/core", "version": "^1.0", "optional": true},
            {"name": "@specforge/checks", "version": "^1.0", "optional": false},
        ])
    );
}

/// D-r44-23: the extension\'s version is the crate\'s, so a bump moves `Cargo.toml` and the lock and no test.
#[test]
fn the_handshake_names_the_crate_version() {
    let host = MockHost::new(build());
    let handshake: serde_json::Value =
        serde_json::from_str(&host.handshake_json()).expect("the handshake is JSON");
    assert_eq!(handshake["version"], env!("CARGO_PKG_VERSION"));
    assert!(
        env!("CARGO_PKG_VERSION").split('.').count() == 3,
        "a release version"
    );
}

/// r34 L12: no dependency the library does not use. `serde_json` is the SDK's JSON crate, linked already; the
/// manifest reader of the verify-path pass uses it.
#[test]
fn serde_json_is_a_dependency_only_while_the_library_uses_it() {
    let manifest = include_str!("../Cargo.toml");
    let dependencies = manifest
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .expect("a [dependencies] table");
    let used = include_str!("../src/passes/verify_paths/manifest.rs")
        .split("#[cfg(test)]")
        .next()
        .is_some_and(|code| code.contains("serde_json::"));
    assert_eq!(dependencies.contains("serde_json"), used, "{dependencies}");
}

#[test]
fn the_family_carries_its_own_licence_texts() {
    assert!(include_str!("../../LICENSE-MIT").contains("MIT License"));
    assert!(include_str!("../../LICENSE-APACHE").contains("Apache License"));
}

#[test]
fn the_tracked_release_is_the_manifests() {
    let manifest = include_str!("../Cargo.toml");
    assert!(
        manifest.contains(&format!("tracks = \"{}\"", gsd_core::TRACKS)),
        "Cargo.toml tracks a different release"
    );
}

/// Every `.rs` file under `dir`.
fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display())) {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// D-r44-20: `tracks` names the snapshot that is vendored. Moving it fails the build until every check reads the new
/// snapshot, which is the README's "moves only when the suite passes".
#[test]
fn tracks_names_the_vendored_snapshot() {
    let version = gsd_core::TRACKS
        .strip_prefix("gsd-core@")
        .expect("TRACKS is gsd-core@<version>");
    let core = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut snapshots: Vec<String> = std::fs::read_dir(core.join("../parity/upstream"))
        .expect("the vendored snapshots")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    snapshots.sort();
    assert_eq!(
        snapshots,
        [format!("v{version}")],
        "one snapshot, the tracked one"
    );
    // Every path in the three crates that names a snapshot directory names that one, and the checks name it through
    // `gsd_kit::snapshot!`, which reads the tracked version. (The needles are built, so this file does not match itself.)
    let needle = ["parity/upstream/", "v"].concat();
    let call = ["snapshot", "!("].concat();
    let mut files = Vec::new();
    for dir in [
        "src",
        "tests",
        "../kit/src",
        "../security/src",
        "../security/tests",
    ] {
        rust_files(&core.join(dir), &mut files);
    }
    let mut named = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a source file");
        named += text.matches(&call).count();
        for (at, _) in text.match_indices(&needle) {
            let rest = &text[at + needle.len()..];
            let found: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            assert_eq!(
                found.trim_end_matches('.'),
                version,
                "{} names another snapshot",
                file.display()
            );
            named += 1;
        }
    }
    assert!(named > 10, "the checks read the snapshot: {named}");
}

#[test]
fn the_code_book_matches_rules_md() {
    let rows = common::rules_md();
    let book = gsd_core::codes::CODES;
    let mut from_md: Vec<&str> = rows.iter().map(|r| r.code.as_str()).collect();
    let mut from_book: Vec<&str> = book.iter().map(|c| c.id).collect();
    from_md.sort_unstable();
    from_book.sort_unstable();
    assert_eq!(
        from_book, from_md,
        "the code book and rules.md list different codes"
    );
    assert_eq!(book.len(), 77);
    for row in &rows {
        let code = book
            .iter()
            .find(|c| c.id == row.code)
            .expect("listed above");
        // A rule off under compat has its severity when on in the strict column.
        let letter = if row.compat == "—" {
            &row.strict
        } else {
            &row.compat
        };
        assert_eq!(
            code.severity.letter().to_string(),
            letter[..1],
            "{}: compat severity",
            row.code
        );
        let strict = if row.strict == "—" {
            letter
        } else {
            &row.strict
        };
        assert_eq!(
            code.strict.letter().to_string(),
            strict[..1],
            "{}: strict severity",
            row.code
        );
        assert_eq!(
            code.id[..1],
            *code.severity.letter().to_string(),
            "{}: a code's letter is its severity",
            row.code
        );
    }
}

/// ADR 0385: the codes the book declares settled later are the rows of rules.md's Settled later table, and each says so
/// in its explanation.
#[test]
fn the_settled_later_codes_are_the_rows_of_rules_md() {
    let table = gsd_kit::markdown::tables(include_str!("../spec/rules.md"))
        .into_iter()
        .find(|t| t.heading == "Settled later")
        .expect("rules.md has a Settled later table");
    let from_md: Vec<&str> = table
        .rows
        .iter()
        .filter_map(|cells| cells.first()?.strip_prefix("gsd/"))
        .collect();
    let from_book: Vec<&str> = gsd_core::codes::CODES
        .iter()
        .filter(|c| c.settled_later)
        .map(|c| c.id)
        .collect();
    assert_eq!(from_book, ["W204", "E301", "W309", "E310"]);
    assert_eq!(from_md, ["W204", "E301", "E310", "W309"]);
    let codes = describe("codes");
    for item in codes["items"].as_array().expect("the code items") {
        let id = item["code"].as_str().expect("a code");
        let settled = from_book.contains(&id);
        assert_eq!(
            item["settled_later"].as_bool().unwrap_or(false),
            settled,
            "{id}: {item}"
        );
        let explanation = item["explanation"].as_str().expect("an explanation");
        assert_eq!(
            explanation.contains("A later step of the authoring settles it"),
            settled,
            "{id}: {explanation}"
        );
    }
}

#[test]
fn the_code_book_golden() {
    common::golden("codebook.json", &describe("codes"));
}

/// ADR 0356: the context route of each role `@gsd/core` spawns, and the two that bound a written context.
#[test]
fn the_contexts_golden() {
    let contexts = describe("contexts");
    assert_eq!(
        contexts["items"].as_array().map(Vec::len),
        Some(14),
        "{contexts}"
    );
    common::golden("contexts.json", &contexts);
}

#[test]
fn the_kinds_golden() {
    common::golden(
        "kinds.json",
        &serde_json::json!({ "entities": describe("entities"), "edges": describe("edges") }),
    );
}

/// ADR 0397 D8: a kind is a workflow record, never inferred from a codebase, when each entity records an act of the
/// work (an event, a session, a run, a round) or what that act met or found; these 27 are, and no other kind.
#[test]
fn the_workflow_records_are_never_inferred() {
    let mut records: Vec<String> = MockHost::new(build())
        .declaration()
        .entities
        .into_iter()
        .filter(|kind| kind.never_inferred)
        .map(|kind| kind.name)
        .collect();
    records.sort();
    let mut expected = [
        "plan_start",
        "summary",
        "deliverable",
        "deviation",
        "pause",
        "handoff",
        "blocker",
        "quick_batch",
        "commit",
        "review",
        "review_concern",
        "revision_conflict",
        "disposition",
        "interview",
        "discussion",
        "verification",
        "verify_gap",
        "override",
        "human_item",
        "uat_session",
        "uat_test",
        "uat_gap",
        "milestone_audit",
        "retrospective",
        "lesson",
        "refactor_proposal",
        "package_audit",
    ];
    expected.sort_unstable();
    assert_eq!(records, expected);
}

/// ADR 0331 D8, ADR 0371 D7: `gsd/requirement-thread` once qualified by the short name, as `specforge trace` follows
/// it from a requirement; ADR 0390 D10: `gsd/milestone-release`, a milestone's release evidence and its phases.
#[test]
fn the_routes_are_declared() {
    assert_eq!(
        describe("routes")["items"],
        serde_json::json!([{
            "name": "requirement-thread",
            "description": "A requirement's thread: its plans, tasks, their commits and the code items they changed, the plans' truths, and its summaries' coverage items",
            "start": "requirement",
            "annotations": [
                {"field": "proof"},
                {"field": "status", "of": "<test.names"},
            ],
            "steps": [
                {"name": "plan", "via": "<plan.requirements", "label": "plan"},
                {"name": "task", "via": "<task.plan"},
                {"name": "commit", "via": "<commit.task", "from": "task",
                    "annotations": [{"field": "linked_by"}]},
                {"name": "item", "via": ".items_changed"},
                {"name": "truth", "via": "<truth.plan", "from": "plan",
                    "annotations": [{"judgement": "E501"}]},
                {"name": "deliverable", "via": "<deliverable.requirement", "from": "start",
                    "label": "deliverable", "annotations": [{"field": "checks.ref"}]},
            ]
        }, {
            "name": "milestone-release",
            "description": "A milestone's release evidence: its API breaks, its release (tag, commit, packages) and its recorded tag, and its phases",
            "start": "milestone",
            "annotations": [
                {"field": "api_breaks"},
                {"field": "release"},
                {"field": "tag"},
            ],
            "steps": [
                {"name": "phase", "via": "<phase.milestone", "label": "phase"},
            ]
        }])
    );
}

/// Every authored path field of `@gsd/core` and the mode its file check follows (ADR 0350): what the kit lists, and
/// what the declaration writes. A history path has no check; every other one checks with `@specforge/checks:file`,
/// waiting for its owner as its mode says.
#[test]
fn the_authored_path_fields_carry_their_owner_mode() {
    use gsd_kit::dsl::{Mode, Writer};
    let authored: Vec<(String, Mode)> = gsd_core::path_fields()
        .into_iter()
        .filter(|p| p.writer == Writer::Author)
        .map(|p| (p.name(), p.mode))
        .collect();
    let row = |name: &str, mode| (name.to_string(), mode);
    let mut expected = vec![
        row("plan.files_modified", Mode::Planned),
        row("plan.files_deleted", Mode::WhileOpen),
        row("plan.context_refs", Mode::Present),
        row("task.files", Mode::Planned),
        row("task.read_first", Mode::Planned),
        row("artifact.path", Mode::Planned),
        row("key_link.from", Mode::Planned),
        row("key_link.to", Mode::Planned),
        row("context.canonical_refs.paths", Mode::Present),
        row("validation.config_file", Mode::Planned),
        row("validation_row.file", Mode::Planned),
        row("wave0_item.path", Mode::Planned),
        row("verify_gap.artifacts.path", Mode::Present),
        row("uat_gap.artifacts.path", Mode::Present),
        row("broken_window.file", Mode::WhileOpen),
        row("refactor_proposal.target_file", Mode::WhileOpen),
        row("deviation.files", Mode::History),
    ];
    let mut found = authored.clone();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(found, expected);
    let mut checked = 0;
    for (name, mode) in authored {
        let mut parts = name.split('.');
        let (kind, field) = (
            parts.next().expect("a kind"),
            parts.next().expect("a field"),
        );
        let mut declared = field_of(kind, field);
        if let Some(member) = parts.next() {
            declared = declared["members"]
                .as_array()
                .and_then(|m| m.iter().find(|m| m["name"] == member))
                .cloned()
                .unwrap_or_else(|| panic!("no member {name}"));
        }
        let checkers: Vec<&str> = declared["checks"]
            .as_array()
            .map(|c| c.iter().filter_map(|c| c["checker"].as_str()).collect())
            .unwrap_or_default();
        let (want_checks, want_while): (&[&str], serde_json::Value) = match mode {
            Mode::History => (&[], serde_json::Value::Null),
            Mode::Present => (&["@specforge/checks:file"], serde_json::Value::Null),
            Mode::Planned => (&["@specforge/checks:file"], "complete".into()),
            Mode::WhileOpen => (&["@specforge/checks:file"], "pending".into()),
        };
        assert_eq!(checkers, want_checks, "{name}");
        assert_eq!(declared["checks_while"], want_while, "{name}");
        checked += usize::from(!checkers.is_empty());
    }
    assert_eq!(checked, 16);
}
