//! The upgrade check (D-r44-19, D-r44-20): a diff of a newer gsd-core against the tracked snapshot writes a backlog that
//! names, per change, the table of `@gsd/core` it lands in. `gsd/parity/upgrade.sh <gsd-core-dir> <tag> [<from-tag>]`
//! extracts the documents of both tags and runs `write_the_backlog`; the other tests run offline on the vendored
//! snapshot.

// The roster, modules and cutover tables are shared with `parity_roster.rs` and `parity_rules.rs`.
#[allow(
    dead_code,
    reason = "a shared table: this check reads the owner of a row, not its reason"
)]
#[path = "parity_roster/assets.rs"]
mod assets;
#[path = "upgrade/citations.rs"]
mod citations;
#[allow(
    dead_code,
    reason = "a shared table: this check reads the owner of a row, not its reason"
)]
#[path = "parity_rules/cutover.rs"]
mod cutover;
#[path = "upgrade/diff.rs"]
mod diff;
#[allow(
    dead_code,
    reason = "a shared table: this check reads the owner of a row, not its reason"
)]
#[path = "parity_roster/modules.rs"]
mod modules;
#[path = "upgrade/spans.rs"]
mod spans;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use assets::{NOT_EMBEDDED, Why};
use cutover::{Class, GATE_CUTOVER};
use diff::{Change, Roster};
use gsd_core::agents::roster::AGENTS;
use gsd_core::hooks::roster::HOOK_ROSTER;
use gsd_core::prompts::asset_paths;
use modules::{MODULES, Module};
use roster::ROSTER;

#[path = "common/roster.rs"]
mod roster;

// `port_map` and the root modules it uses, once each.
#[path = "common/asset_code.rs"]
mod asset_code;
#[path = "common/command_word.rs"]
mod command_word;
#[path = "common/files.rs"]
mod files;
#[path = "common/ledger.rs"]
mod ledger;
#[path = "common/port_map.rs"]
mod port_map;
#[path = "common/specforge_only.rs"]
mod specforge_only;

const MANIFEST: &str = include_str!(gsd_kit::snapshot!("INVENTORY-MANIFEST.json"));
const CAPABILITY_IDS: &str = include_str!(gsd_kit::snapshot!("capability-ids.json"));
const CONFIG: &str = include_str!(gsd_kit::snapshot!("config-schema.manifest.json"));
const SETTINGS_MD: &str = include_str!("../spec/settings.md");
const README: &str = include_str!("../../README.md");

fn core_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn snapshot() -> Roster {
    diff::roster(MANIFEST, CAPABILITY_IDS, CONFIG)
}

const HOOK_REGISTRATION: &str =
    "hook registration: `specforge install` writes each host's hooks from HOOK_ROSTER";
const HOOK_LIBRARY: &str = "a helper of the hooks: ported inside the hook it serves (HOOK_ROSTER)";

/// Upstream paths no family of the inventory manifest names, and the table or reason that covers each. A name ending
/// in `*` is a prefix.
const NOT_IN_MANIFEST: &[(&str, &str)] = &[
    (
        "gsd-core/bin/gsd-tools.cjs",
        "MODULES router rows (not applicable): typed `specforge gsd` commands replaced gsd-tools' argv router",
    ),
    (
        "gsd-core/bin/shared/model-catalog.json",
        "ported in src/settings/models.rs: the snapshot vendors it (SOURCE.md) and tests/models.rs reads that copy",
    ),
    (
        "gsd-core/bin/shared/runtime-aliases.manifest.json",
        "host: `specforge install` names each host it renders for; MODULES `runtime-*` (host: specforge install)",
    ),
    (
        "gsd-core/bin/verify-reapply-patches.cjs",
        "not applicable: the hunk check of /gsd-reapply-patches, whose workflow is NOT_EMBEDDED (install refuses an edited file)",
    ),
    (
        "gsd-core/bin/shared/config-*",
        "settings roster: spec/settings.md and the `(roster)` config rows",
    ),
    (
        "gsd-core/templates/DEBUG.md",
        "owned by @gsd/ops: the template of NOT_EMBEDDED `debug.md`",
    ),
    (
        "gsd-core/templates/README.md",
        "not applicable: the registry of the .planning/ root artifacts gsd-health reads; the kinds are typed .spec files",
    ),
    (
        "gsd-core/templates/continue-here.md",
        "not applicable: the .continue-here.md handoff template; a handoff is the `handoff` entity (src/kinds/execute.rs)",
    ),
    (
        "gsd-core/templates/config.json",
        "not applicable: the .planning/config.json template; settings live in specforge.json (spec/settings.md)",
    ),
    (
        "gsd-core/workflows/section-manifest.json",
        "not applicable: the data of MODULES `section-manifest.cjs`",
    ),
    ("hooks/hooks.json", HOOK_REGISTRATION),
    ("hooks/managed-hooks-registry.cjs", HOOK_REGISTRATION),
    ("hooks/lib/*", HOOK_LIBRARY),
    ("tests/fixtures/gate-cutover/arms.cjs", GATE_CUTOVER_BUILDER),
    (
        "tests/fixtures/gate-cutover/fail-read-preload.cjs",
        GATE_CUTOVER_BUILDER,
    ),
];

/// The two fixture builders beside the gate-cutover verdicts.
const GATE_CUTOVER_BUILDER: &str = "not applicable: the fixture builders of the gate-cutover verdicts (the arm catalogue, the read preload); each verdict is a GATE_CUTOVER row";

fn not_in_manifest(path: &str) -> Option<String> {
    NOT_IN_MANIFEST
        .iter()
        .find(|(pattern, _)| match pattern.strip_suffix('*') {
            Some(prefix) => path.starts_with(prefix),
            None => *pattern == path,
        })
        .map(|(_, why)| (*why).to_string())
}

/// The files of `gsd/` that port each copied upstream suite.
fn suite_porters() -> &'static BTreeMap<String, Vec<String>> {
    static PORTERS: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    PORTERS.get_or_init(|| citations::suite_porters(core_dir().parent().expect("gsd/")))
}

/// The backlog's owner text of a `NOT_EMBEDDED` row.
fn not_embedded_owner(why: &Why) -> String {
    match why {
        Why::Owned(ext) => format!("NOT_EMBEDDED: owned by {ext}"),
        Why::Command(name) => format!("NOT_EMBEDDED: the command `{name}`"),
        Why::NotApplicable(_) => "NOT_EMBEDDED: not applicable".to_string(),
        Why::Later(_) => "NOT_EMBEDDED: later".to_string(),
    }
}

/// Which table of `@gsd/core` claims `item` of `family`, if any.
fn owner(family: &str, item: &str) -> Option<String> {
    match family {
        "commands" => {
            let stem = item.strip_prefix("/gsd-").unwrap_or(item);
            ROSTER
                .iter()
                .any(|(n, _)| *n == stem)
                .then(|| "ROSTER".to_string())
        }
        "agents" => {
            let base = item.strip_suffix(".compact").unwrap_or(item);
            AGENTS
                .iter()
                .any(|a| a.id == base)
                .then(|| "AGENTS".to_string())
                .or_else(|| {
                    let table = include_str!("../contributions/README.md");
                    table
                        .contains(&format!("`{base}`"))
                        .then(|| "the Agents table of contributions/README.md".to_string())
                })
        }
        "hooks" => HOOK_ROSTER
            .iter()
            .any(|(f, _)| *f == item)
            .then(|| "HOOK_ROSTER".to_string()),
        "cli_modules" => MODULES
            .iter()
            .find(|(pattern, _)| match pattern.strip_suffix('*') {
                Some(prefix) => item.starts_with(prefix),
                None => *pattern == item,
            })
            .map(|(pattern, module)| {
                let what = match module {
                    Module::Ported(file) => format!("ported in {file}"),
                    Module::Host(command) => format!("host: {command}"),
                    Module::Owned(ext) => format!("owned by {ext}"),
                    Module::NotApplicable(_) => "not applicable".to_string(),
                };
                format!("MODULES `{pattern}` ({what})")
            }),
        "workflows" | "references" | "workflow_modes" | "workflow_steps" | "workflow_detail"
        | "workflow_templates" => {
            let base = if family == "references" {
                "gsd-core/references/"
            } else {
                "gsd-core/workflows/"
            };
            if asset_paths().any(|p| p == format!("{base}{item}")) {
                return Some("the asset table (src/prompts/assets.rs)".to_string());
            }
            NOT_EMBEDDED
                .iter()
                .find(|(f, i, _)| *f == family && *i == item)
                .map(|(_, _, why)| not_embedded_owner(why))
                .or_else(|| not_in_manifest(&format!("{base}{item}")))
        }
        "templates" => {
            let path = format!("gsd-core/templates/{item}");
            if asset_paths().any(|p| p == path) {
                return Some("the asset table (src/prompts/assets.rs)".to_string());
            }
            not_in_manifest(&path)
        }
        "suites" => suite_porters()
            .get(item)
            .map(|files| format!("ported by {}", files.join(", "))),
        "other" => not_in_manifest(item),
        "capabilities" => README
            .contains(item)
            .then(|| "the README capability table".to_string()),
        "config" => SETTINGS_MD
            .contains(&format!("`{item}`"))
            .then(|| "spec/settings.md".to_string()),
        "gate_cutover" => GATE_CUTOVER
            .iter()
            .find(|(n, _)| *n == item)
            .map(|(_, class)| {
                let word = match class {
                    Class::Reproduced(_) => "reproduced",
                    Class::ByConstruction(_) => "by construction",
                    Class::Owned(_) => "owned by an extension",
                    Class::NotApplicable(_) => "not applicable",
                    Class::NotReproduced(_) => "not reproduced",
                    Class::Diverges(_) => "diverges",
                };
                format!("GATE_CUTOVER ({word})")
            })
            .or_else(|| not_in_manifest(&format!("tests/fixtures/gate-cutover/{item}"))),
        _ => None,
    }
}

fn tracked() -> String {
    format!("v{}", gsd_core::TRACKS.trim_start_matches("gsd-core@"))
}

/// Whether the backlog of `tag` is written after the move: `tracks` names `tag`.
fn after_the_move(tag: &str) -> bool {
    tag == tracked()
}

/// The move is the tracked tag's: a backlog of two foreign tags, written while another is tracked, is not after it.
#[test]
fn only_the_tracked_tag_is_after_the_move() {
    assert!(after_the_move(&tracked()));
    assert!(!after_the_move("v1.26.0"));
}

#[test]
fn upgrade_diff_of_the_tracked_release_is_empty() {
    let old = snapshot();
    let rows = diff::backlog(&old, &old, &[], &owner, &BTreeMap::new());
    assert!(rows.is_empty(), "{rows:?}");
    let text = diff::render(&tracked(), &tracked(), &rows, &[]);
    assert!(text.contains("Nothing changed"), "{text}");
    assert_eq!(tracked(), concat!("v", gsd_kit::tracked_version!()));
}

/// A later row is owned in the backlog by its own disposition, not by another's.
#[test]
fn a_later_row_is_owned_in_the_backlog() {
    let later = Why::Later("the advisor pre-filter capability waits for its round");
    assert_eq!(not_embedded_owner(&later), "NOT_EMBEDDED: later");
}

/// `upgrade.sh` re-writing a backlog keeps the part written by hand: the existing file from its line
/// `## Beyond the manifest` to its end, byte for byte, after the fresh table.
#[test]
fn a_rewritten_backlog_keeps_what_was_written_by_hand() {
    let fresh = "# Parity backlog: gsd-core v1.25.0 against v1.24.0\n\n| new row |\n\n\
                 ## Port spans the tag changes\n\nNone.\n";
    let hand =
        "## Beyond the manifest\n\nWritten by hand.\n\n### Follow-ups\n\n- **F1** a follow-up\n";
    let old = format!(
        "# Parity backlog: old\n\n| old row |\n\n## Port spans the tag changes\n\n| old |\n\n{hand}"
    );
    assert_eq!(
        diff::kept(Some(&old), fresh, None),
        format!("{fresh}\n{hand}")
    );
    assert_eq!(diff::kept(Some("# no hand section\n"), fresh, None), fresh);
    assert_eq!(diff::kept(None, fresh, None), fresh);
}

/// After the move (`tracks` names the new tag) the lock holds the new tag's line numbers while the diff names the old
/// tag's, so a re-write keeps the first run's port spans (parity README, step 6), renders each one's last column from
/// the lock as it is now (`spans::section`), and keeps the hand section.
#[test]
fn a_backlog_rewritten_after_the_move_keeps_its_first_port_spans_and_reads_where_each_stands() {
    let first = "## Port spans the tag changes\n\nFirst run.\n\n\
                 | Asset | Upstream lines | Span | Group | At v1.24.0 |\n|---|---|---|---|---|\n\
                 | `a.md` | 1+2 | own | g | phase 22: `resync` |\n| `a.md` | 7+1 | kept |  | holds: kept |\n\n";
    let old = format!("# old\n\n| old row |\n\n{first}## Beyond the manifest\n\nby hand\n");
    let fresh =
        "# new\n\n| new row |\n\n## Port spans the tag changes\n\n| `a.md` | 9+2 | own | g |\n";
    let spans = spans::first_spans(&old);
    assert_eq!(
        spans,
        [
            spans::Span {
                asset: "a.md".into(),
                up: 1,
                n: 2,
                kept: false,
                group: "g".into()
            },
            spans::Span {
                asset: "a.md".into(),
                up: 7,
                n: 1,
                kept: true,
                group: String::new()
            },
        ]
    );
    let standings: Vec<(spans::Span, String)> = spans
        .into_iter()
        .zip([
            "ported: `answer`",
            "holds: kept, upstream's text at v1.24.0",
        ])
        .map(|(s, at)| (s, at.to_string()))
        .collect();
    let section = spans::section("v1.24.0", "v1.19.0", &standings);
    let text = diff::kept(Some(&old), fresh, Some(&section));
    assert_eq!(
        text,
        format!("# new\n\n| new row |\n\n{section}\n## Beyond the manifest\n\nby hand\n")
    );
    // the first run's spans, each with its column as the lock reads now
    for row in [
        "| `a.md` | 1+2 | own | g | ported: `answer` |\n",
        "| `a.md` | 7+1 | kept |  | holds: kept, upstream's text at v1.24.0 |\n",
    ] {
        assert!(text.contains(row), "{row} in {text}");
    }
    assert!(!text.contains("resync"), "{text}");
    // before the move (no section given) the fresh spans stand
    assert_eq!(
        diff::kept(Some(&old), fresh, None),
        format!("{fresh}\n## Beyond the manifest\n\nby hand\n")
    );
    // a file with no spans section has no first spans
    assert!(spans::first_spans("# old\n").is_empty());
    // a fresh backlog with no spans heading (a tag against itself) never drops the first run's spans silently
    let nothing = "# new\n\nNothing changed in the families the parity suite compares.\n";
    let dropped = std::panic::catch_unwind(|| diff::kept(Some(&old), nothing, Some(&section)))
        .expect_err("a section with nowhere to go");
    let said = dropped
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        said.contains("no `## Port spans the tag changes` heading"),
        "{said}"
    );
}

#[test]
fn a_changed_upstream_file_lands_in_the_backlog_with_its_owner() {
    let old = snapshot();
    let mut new = old.clone();
    new.families
        .get_mut("commands")
        .expect("commands")
        .insert("/gsd-brand-new".into());
    new.families
        .get_mut("hooks")
        .expect("hooks")
        .remove("gsd-statusline.js");
    new.capabilities.insert("brand-new-capability".into());
    new.keys.insert("workflow.brand_new".into());
    new.keys.remove("workflow.inline_plan_threshold");
    let changed = diff::changes(concat!(
        "A\tcommands/gsd/brand-new.md\nD\thooks/gsd-statusline.js\nM\tsrc/schema-detect.cts\n",
        "M\tgsd-core/workflows/plan-phase.md\n",
        "M\ttests/fixtures/gate-cutover/decision-coverage-plan-uncovered.json\n",
        "M\tsrc/never-heard-of-it.cts\n",
        "M\tgsd-core/templates/verification-report.md\nM\tgsd-core/templates/DEBUG.md\n",
        "M\tgsd-core/templates/never-heard-of-it.md\n",
        "M\tsrc/health-diagnostic-rules/phase-structure.cts\n",
        "M\tgsd-core/bin/lib/capability-registry.cjs\nM\tgsd-core/bin/gsd-tools.cjs\n",
        "M\tgsd-core/bin/shared/config-schema.manifest.json\n",
        "M\thooks/hooks.json\nM\thooks/managed-hooks-registry.cjs\nM\thooks/lib/isolation-sentinel.js\n",
        "M\tgsd-core/workflows/section-manifest.json\n",
        "M\ttests/gsd-statusline.test.cjs\nM\ttests/runtime-converters.test.cjs\n",
        "M\ttests/never-heard-of-it.test.cjs\n",
    ));
    assert_eq!(changed.len(), 20);
    let cites = citations::index(&core_dir());
    let rows = diff::backlog(&old, &new, &changed, &owner, &cites);
    let owner_of = |path: &str| -> String {
        rows.iter()
            .find(|r| r.path == path)
            .unwrap_or_else(|| panic!("no row for {path}: {rows:#?}"))
            .owner
            .clone()
    };
    assert_eq!(owner_of("commands/gsd/brand-new.md"), "unowned");
    let statusline = owner_of("hooks/gsd-statusline.js");
    assert!(
        statusline.starts_with("HOOK_ROSTER; cited by ")
            && statusline.contains("src/hooks/statusline.rs"),
        "{statusline}"
    );
    assert!(
        owner_of("src/schema-detect.cts").contains("MODULES"),
        "{rows:#?}"
    );
    assert!(
        owner_of("src/schema-detect.cts").contains("cited by src/passes/schema_drift"),
        "{rows:#?}"
    );
    assert!(owner_of("gsd-core/workflows/plan-phase.md").contains("asset table"));
    assert!(
        owner_of("tests/fixtures/gate-cutover/decision-coverage-plan-uncovered.json")
            .contains("reproduced")
    );
    assert_eq!(owner_of("src/never-heard-of-it.cts"), "unowned");
    // The paths no family of the manifest names: templates, nested and built modules, the router, the config
    // manifests, the hook registration, the section manifest and the copied suites.
    for (path, owned_by) in [
        ("gsd-core/templates/verification-report.md", "asset table"),
        ("gsd-core/templates/DEBUG.md", "@gsd/ops"),
        (
            "src/health-diagnostic-rules/phase-structure.cts",
            "MODULES `health-diagnostic*`",
        ),
        (
            "gsd-core/bin/lib/capability-registry.cjs",
            "MODULES `capability-*`",
        ),
        ("gsd-core/bin/gsd-tools.cjs", "router"),
        (
            "gsd-core/bin/shared/config-schema.manifest.json",
            "settings roster",
        ),
        ("hooks/hooks.json", "HOOK_ROSTER"),
        ("hooks/managed-hooks-registry.cjs", "HOOK_ROSTER"),
        ("hooks/lib/isolation-sentinel.js", "HOOK_ROSTER"),
        (
            "gsd-core/workflows/section-manifest.json",
            "`section-manifest.cjs`",
        ),
        (
            "tests/gsd-statusline.test.cjs",
            "ported by core/src/hooks/statusline/tests/line.rs",
        ),
        (
            "tests/runtime-converters.test.cjs",
            "ported by kit/src/prompt/host/tests.rs",
        ),
    ] {
        let owner = owner_of(path);
        assert!(owner.contains(owned_by), "{path}: {owner}");
    }
    assert_eq!(
        owner_of("gsd-core/templates/never-heard-of-it.md"),
        "unowned"
    );
    assert_eq!(owner_of("tests/never-heard-of-it.test.cjs"), "unowned");
    // The roster items no path explains: a capability and two config keys.
    assert_eq!(owner_of("(roster) brand-new-capability"), "unowned");
    assert_eq!(owner_of("(roster) workflow.brand_new"), "unowned");
    assert_eq!(
        owner_of("(roster) workflow.inline_plan_threshold"),
        "spec/settings.md"
    );
    // Each change is one row: the new command is not listed again by the roster.
    assert_eq!(
        rows.iter()
            .filter(|r| r.path.contains("brand-new") && r.family == "commands")
            .count(),
        1
    );
    let text = diff::render("v9.9.9", &tracked(), &rows, &[]);
    assert!(
        text.contains("| commands | added | `commands/gsd/brand-new.md` | unowned |"),
        "{text}"
    );
    assert!(
        text.contains("## Port spans the tag changes\n\nNone.\n"),
        "{text}"
    );
}

/// An upstream bump names the lock rows over each line it changes: one line inside a kept row and one inside an own
/// row of `plan-phase.md` touch exactly those two rows.
#[test]
fn a_changed_upstream_line_lists_the_spans_over_it() {
    let path = "gsd-core/workflows/plan-phase.md";
    let rows = port_map::lock_rows();
    let of: Vec<&port_map::Row> = rows.iter().filter(|r| r.asset == path).collect();
    let kept = *of.iter().find(|r| r.kept).expect("a kept row");
    let own = *of.iter().find(|r| !r.kept && r.n > 0).expect("an own row");
    // a workflow has no frontmatter: the body is the whole upstream file
    let (mut lines, offset) = port_map::upstream_body(path);
    assert_eq!(offset, 0);
    let old = lines.join("\n");
    // a middle line: an insertion row holds the line it precedes, the first of a kept run
    for row in [kept, own] {
        lines[row.up - 1 + row.n / 2].push_str(" (changed upstream)");
    }
    let new = lines.join("\n");
    let touched = port_map::port_changed::changed(&rows, path, &old, &new);
    let mut both = vec![kept, own];
    both.sort_by_key(|r| r.up);
    assert_eq!(touched, both);
    let text = diff::render("v9.9.9", &tracked(), &[], &touched);
    let section = text
        .split_once("## Port spans the tag changes")
        .expect("the section")
        .1;
    for row in [kept, own] {
        let line = format!("| `{path}` | {}+{} |", row.up, row.n);
        assert!(section.contains(&line), "{line} in {section}");
    }
}

#[test]
fn every_citation_names_a_file_of_the_snapshot() {
    let cites = citations::index(&core_dir());
    assert!(
        cites.len() >= 30,
        "the headers cite upstream files: {}",
        cites.len()
    );
    let roster = snapshot();
    let vendored = core_dir().join("../parity/upstream").join(tracked());
    let missing: Vec<&String> = cites
        .keys()
        .filter(|path| {
            let (family, item) = diff::locate(path);
            let listed = roster
                .families
                .get(&family)
                .is_some_and(|items| items.contains(&item));
            !(vendored.join(path).is_file() || listed)
        })
        .collect();
    assert!(
        missing.is_empty(),
        "cited, and neither vendored nor in the manifest: {missing:?}"
    );
}

#[test]
fn upgrade_sh_parses() {
    let script = core_dir().join("../parity/upgrade.sh");
    let parsed = Command::new("bash")
        .arg("-n")
        .arg(&script)
        .status()
        .expect("bash");
    assert!(parsed.success(), "bash -n");
    let run = Command::new("bash").arg(&script).output().expect("bash");
    assert!(!run.status.success(), "no argument is an error");
    let usage = String::from_utf8_lossy(&run.stderr);
    assert!(
        usage.contains("usage: upgrade.sh <gsd-core-dir> <tag> [<from-tag>]"),
        "{usage}"
    );
    // a tag against itself: after the move the from-tag defaults to the tag, so it must be named
    let tracked = tracked();
    for args in [vec![tracked.as_str()], vec!["v9.9.9", "v9.9.9"]] {
        let run = Command::new("bash")
            .arg(&script)
            .arg("/nonexistent")
            .args(&args)
            .output()
            .expect("bash");
        let said = String::from_utf8_lossy(&run.stderr);
        assert!(
            !run.status.success() && said.contains("itself: name the tag it compares against"),
            "{args:?}: {said}"
        );
    }
}

/// Writes `gsd/parity/backlog/<tag>.md`. Run by `upgrade.sh`, which extracts the documents of the tag into
/// `GSD_UPGRADE_DIR/to` and of the tag it compares against (`GSD_UPGRADE_FROM`, the tracked one by default) into
/// `GSD_UPGRADE_DIR/from`, with both tags' copies of each changed upstream prompt under `{from,to}/files`.
#[test]
#[ignore = "run by gsd/parity/upgrade.sh"]
fn write_the_backlog() {
    let dir = PathBuf::from(std::env::var("GSD_UPGRADE_DIR").expect("GSD_UPGRADE_DIR"));
    let tag = std::env::var("GSD_UPGRADE_TAG").expect("GSD_UPGRADE_TAG");
    let from = std::env::var("GSD_UPGRADE_FROM").expect("GSD_UPGRADE_FROM");
    let read = |name: &str| {
        std::fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"))
    };
    let roster_of = |side: &str| {
        diff::roster(
            &read(&format!("{side}/INVENTORY-MANIFEST.json")),
            &read(&format!("{side}/capability-ids.json")),
            &read(&format!("{side}/config-schema.manifest.json")),
        )
    };
    let changed: Vec<Change> = diff::changes(&read("changes.txt"));
    let rows = diff::backlog(
        &roster_of("from"),
        &roster_of("to"),
        &changed,
        &owner,
        &citations::index(&core_dir()),
    );
    // the port spans each changed upstream file's diff touches; a file the tag deletes reads as empty
    let lock = port_map::lock_rows();
    let paths: BTreeSet<&str> = lock
        .iter()
        .map(|r| port_map::upstream_path(&r.asset))
        .collect();
    let mut touched = Vec::new();
    for path in paths {
        let Ok(old) = std::fs::read_to_string(dir.join("from/files").join(path)) else {
            continue;
        };
        let new = std::fs::read_to_string(dir.join("to/files").join(path)).unwrap_or_default();
        touched.extend(port_map::port_changed::changed(&lock, path, &old, &new));
    }
    let out = core_dir().join("../parity/backlog");
    std::fs::create_dir_all(&out).expect("the backlog dir");
    let path = out.join(format!("{tag}.md"));
    // a re-write keeps the hand section and, once `tracks` moved, the first run's port spans (README, step 6), each
    // read where it stands in the lock now
    let existing = std::fs::read_to_string(&path).ok();
    let fresh = diff::render(&tag, &from, &rows, &touched);
    let first = match &existing {
        Some(old) if after_the_move(&tag) => spans::first_spans(old),
        _ => Vec::new(),
    };
    let section = (!first.is_empty()).then(|| {
        // the spans are in the first run's from-tag's line numbers, as its section says: only that tag reads them
        let first_from = existing
            .as_deref()
            .and_then(spans::first_from)
            .expect("the first run's section names its from-tag");
        assert_eq!(
            from, first_from,
            "the first run's spans are in {first_from}'s line numbers: run upgrade.sh <dir> {tag} {first_from}"
        );
        let file = |side: &str, span: &spans::Span| {
            let at = dir
                .join(side)
                .join("files")
                .join(port_map::upstream_path(&span.asset));
            std::fs::read_to_string(at).ok()
        };
        let standings = spans::standings(&tag, &first_from, &lock, first, file);
        spans::section(&tag, &first_from, &standings)
    });
    std::fs::write(
        &path,
        diff::kept(existing.as_deref(), &fresh, section.as_deref()),
    )
    .expect("the backlog");
    let kinds: BTreeSet<&str> = rows.iter().map(|r| r.change).collect();
    eprintln!("{} rows ({kinds:?})", rows.len());
}
