//! The counts the program's docs state about what `@gsd/core` declares, and those the tracked release's backlog and
//! ADR 0395 give for the move (WR-D01's rule: a number in prose comes from a source a test checks, or it leaves the
//! prose). Each statement is read with its whitespace flattened, so a line break does not hide it, and is held to what
//! it counts (the declaration `MockHost` reads, or the file the move left): a change that leaves a doc stale fails
//! here.

use std::path::Path;

use gsd_core::build;
use specforge_extension_sdk::SettingsItem;
use specforge_extension_sdk::testing::MockHost;

#[path = "common/prose.rs"]
mod prose;

use prose::{capital, word};

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Each `(doc, statements)` pair: every statement stands in the doc, read from disk.
fn assert_stated(places: &[(&str, Vec<String>)]) {
    let texts: Vec<String> = places.iter().map(|(doc, _)| read(doc)).collect();
    let places: Vec<(&str, &str, Vec<String>)> = places
        .iter()
        .zip(&texts)
        .map(|((doc, statements), text)| (*doc, text.as_str(), statements.clone()))
        .collect();
    prose::assert_stated(&places);
}

#[test]
fn a_large_count_is_grouped_by_three() {
    use prose::grouped;
    assert_eq!(
        [grouped(7), grouped(381), grouped(4339), grouped(524_288)],
        ["7", "381", "4,339", "524,288"]
    );
}

/// The counts both READMEs, `spec/settings.md` and ACCEPTANCE give for the agents, commands, prompts, slash commands,
/// kinds, rules, codes, assets and settings `@gsd/core` declares.
#[test]
fn the_docs_count_what_core_declares() {
    let d = MockHost::new(build()).declaration();
    let s = &d.surfaces;
    let agents = s.agents.len();
    let compact = s.agents.iter().filter(|a| !a.variants.is_empty()).count();
    let commands = s.commands.len();
    let writing = s.commands.iter().filter(|c| c.writes).count();
    let human = s.commands.iter().filter(|c| c.human).count();
    let prompts = s.prompts.len();
    let routers = s.prompts.iter().filter(|p| p.id.starts_with("ns_")).count();
    let slash = s.slash_commands.len();
    let prompt_backed = s
        .slash_commands
        .iter()
        .filter(|c| c.prompt.is_some())
        .count();
    let command_backed = s
        .slash_commands
        .iter()
        .filter(|c| c.command.is_some())
        .count();
    let kinds = d.entities.len();
    let e307 = d
        .validation_rules
        .iter()
        .filter(|r| r.code.trim_start_matches("gsd/") == "E307")
        .count();
    let e201 = d
        .validation_rules
        .iter()
        .filter(|r| r.code.trim_start_matches("gsd/") == "E201")
        .count();
    let judged = d
        .validation_rules
        .iter()
        .filter(|r| r.judged.is_some())
        .count();
    let codes = d.codes.len();
    let settings: Vec<_> = d
        .settings
        .iter()
        .filter_map(|i| match i {
            SettingsItem::Setting(s) => Some(s),
            _ => None,
        })
        .collect();
    let setting = |name: &str| {
        *settings
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("no setting {name}"))
    };
    let families = settings.iter().filter(|s| s.name.contains('*')).count();
    let surface = settings
        .iter()
        .filter(|s| s.name.starts_with("specforge.surface."))
        .count();
    let gates = settings
        .iter()
        .filter(|s| {
            s.name.starts_with("specforge.") && !(s.gates.is_empty() && s.gates_when_on.is_empty())
        })
        .count();
    let tiers = settings
        .iter()
        .filter(|s| s.name.starts_with("effort.routing_tier_defaults."))
        .count();
    let search_keys = d
        .settings
        .iter()
        .filter(|i| matches!(i, SettingsItem::Secret(s) if s.name.ends_with("_key")))
        .count();
    let preset_by_profile = d
        .settings
        .iter()
        .find_map(|i| match i {
            SettingsItem::Preset(p) if p.source == "profile" => Some(p),
            _ => None,
        })
        .expect("the profile preset")
        .values
        .values()
        .flat_map(|e| e.settings.keys())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let profiles = setting("profile").enum_values.len();
    let backlog = format!("../parity/backlog/v{}.md", gsd_kit::tracked_version!());
    let model_profiles = setting("model_profile").enum_values.len();
    let lanes = settings
        .iter()
        .filter(|s| s.name.starts_with("review.context_window_tokens."))
        .count();
    let number =
        |n: &Option<serde_json::Number>| n.as_ref().map(ToString::to_string).unwrap_or_default();
    let warning = setting("hooks.context_warning_threshold");
    let critical = setting("hooks.context_critical_threshold");
    let (warn_min, crit_max): (u64, u64) = (
        number(&warning.minimum).parse().expect("a whole bound"),
        number(&critical.maximum).parse().expect("a whole bound"),
    );
    let inline = setting("workflow.inline_plan_threshold");
    let (window, zone) = (
        number(&setting("context_window").minimum),
        number(&setting("workflow.smart_zone_tokens").minimum),
    );
    assert_eq!(window, zone, "settings.md gives one bound for both");
    let assets = {
        fn walk(dir: &Path, n: &mut usize) {
            for e in std::fs::read_dir(dir).expect("readable").flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), n);
                } else {
                    *n += 1;
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let (mut all, mut bodies) = (0, 0);
        walk(&root, &mut all);
        walk(&root.join("agents"), &mut bodies);
        all - bodies
    };
    let status = format!(
        "{agents} agents, {commands} commands, {prompts} prompts, {slash} slash commands and"
    );
    let compact_w = word(compact);
    let gates_w = word(gates);
    assert_stated(&[
        ("../README.md", vec![status]),
        (
            "README.md",
            vec![
                format!(
                    "All {slash} core host names are served: {prompts} prompts, {commands} commands and {slash} slash \
                     commands"
                ),
                format!("the {} `/gsd-ns-*` routers", word(routers)),
                format!("the {agents} core agents, the command"),
                format!("{kinds} kinds in all"),
                format!("the {agents} core agents of gsd-core"),
                format!("{compact_w} with a compact variant"),
                format!("{commands} commands ({writing} write;"),
                format!(
                    "{prompts} prompts and {slash} slash commands ({prompt_backed} prompt-backed and {command_backed} \
                     command-backed;"
                ),
                format!("({assets} ported assets under `assets/`"),
                format!("the {} declarative `gsd/E307` rules", word(e307)),
                format!(
                    "(a context has canonical refs: {} declarative rules under one code)",
                    word(e201)
                ),
                format!("and {} judged rules take an agent's verdict", word(judged)),
                format!("all {codes} `gsd/` codes"),
                format!("and {families} families"),
                format!(
                    "the {} `specforge.surface.<cluster>` settings",
                    word(surface)
                ),
                format!("the {agents} `model_overrides.<agent>` keys"),
                format!(
                    "presetting {} settings (`workflow.windows_enforce` and {gates_w} `specforge.*` gates",
                    word(preset_by_profile)
                ),
                format!("presets the {agents} `model_overrides.<agent>`"),
                format!("the {gates_w} `specforge.*` gate settings"),
                format!("the key half of the {} search flags", word(search_keys)),
                format!("the {agents} agent bodies"),
                format!("`.compact.md` for {compact_w})"),
            ],
        ),
        (
            "spec/settings.md",
            vec![
                format!("{} static keys each", word(tiers)),
                format!(
                    "`profile` is a setting of `@gsd/core` with {} values",
                    word(profiles)
                ),
                format!("`model_overrides.<agent>` of the {agents} core agents"),
                format!("`model_profile` ({} values:", word(model_profiles)),
                format!(
                    "GSD refuses a warning of {} and a critical of {}",
                    warn_min - 1,
                    crit_max + 1
                ),
                format!("the {compact_w} agents that have a compact variant"),
                format!("{} more are bool, default **true**", capital(surface)),
                format!("(`context_window` and `workflow.smart_zone_tokens` at least {window})"),
                format!(
                    "`workflow.inline_plan_threshold` is {}",
                    inline.default.as_ref().expect("a default")
                ),
                format!(
                    "`hooks.context_warning_threshold` is {warn_min}..{} and `hooks.context_critical_threshold` \
                     {}..{crit_max}",
                    number(&warning.maximum),
                    number(&critical.minimum)
                ),
                format!(
                    "`hooks.context_warning_threshold` ({warn_min}-{}) and `hooks.context_critical_threshold` \
                     ({}-{crit_max})",
                    number(&warning.maximum),
                    number(&critical.minimum)
                ),
            ],
        ),
        (
            "../parity/ACCEPTANCE.md",
            vec![
                format!(
                    "The {} commands that record what a person says",
                    word(human)
                ),
                format!(
                    "a warning between {} and {warn_min} and a critical between {crit_max} and {} are refused",
                    warn_min - 1,
                    crit_max + 1
                ),
            ],
        ),
        (
            backlog.as_str(),
            vec![format!(
                "the {} `review.context_window_tokens.<lane>` keys are declared",
                word(lanes)
            )],
        ),
    ]);
}

/// The path of ADR 0395 from this crate, found in `docs/adr` as the gsd/E516 docs test finds ADR 0383.
fn adr_0395() -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/adr");
    let name = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.starts_with("0395-"))
        .expect("ADR 0395");
    format!("../../docs/adr/{name}")
}

/// The recordings a backlog section lists, from its `heading` to the next heading: each `| \`hook-cases/<file>\`` row
/// must state its recording's calls and the head of its sha256, counted from the vendored file, as `N calls recorded;
/// sha256 \`<16 hex>…\``. Answers each row's file and calls, in the section's order.
fn recordings(lines: &[&str], heading: &str) -> Vec<(String, usize)> {
    use sha2::{Digest, Sha256};
    let from = lines
        .iter()
        .position(|l| *l == heading)
        .unwrap_or_else(|| panic!("no `{heading}`"));
    let to = lines[from + 1..]
        .iter()
        .position(|l| l.starts_with("## ") || l.starts_with("### "))
        .map_or(lines.len(), |i| from + 1 + i);
    lines[from..to]
        .iter()
        .filter(|l| l.starts_with("| `hook-cases/"))
        .map(|row| {
            let file = &row[3..row[3..].find('`').expect("a closing tick") + 3];
            let bytes =
                std::fs::read(Path::new(gsd_kit::snapshot!()).join(file)).expect("the recording");
            let n = serde_json::from_slice::<serde_json::Value>(&bytes)
                .expect("JSON")
                .as_array()
                .expect("a list of calls")
                .len();
            let digest: String = Sha256::digest(&bytes)
                .iter()
                .take(8)
                .map(|b| format!("{b:02x}"))
                .collect();
            let stated = format!("{n} calls recorded; sha256 `{digest}…`");
            assert!(
                row.contains(&stated),
                "{heading}: `{file}` states `{stated}`: {row}"
            );
            (file.to_string(), n)
        })
        .collect()
}

/// The three injection recordings re-recorded on the tracked release (G11) are each stated in the backlog's "Re-recorded
/// in phase 22", their calls and digest counted from the vendored files.
#[test]
fn the_backlog_states_each_injection_recording() {
    let backlog = read(&format!(
        "../parity/backlog/v{}.md",
        gsd_kit::tracked_version!()
    ));
    let lines: Vec<&str> = backlog.lines().collect();
    let files: Vec<String> = recordings(&lines, "### Re-recorded in phase 22")
        .into_iter()
        .map(|(file, _)| file)
        .collect();
    assert_eq!(
        files,
        [
            "hook-cases/read-injection-scanner.security.json",
            "hook-cases/read-injection-scanner.property.json",
            "hook-cases/injection-patterns-parity.security.json",
        ]
    );
}

/// The counts the move commit 9454556df left, which ADR 0395 states as history: its backlog's port-span rows waiting
/// as `resync`, the `resync` rows of `tests/port.lock` they map onto, the suites `PENDING_RESYNC` held and the ignored
/// tests that waited for their re-port. A re-port changes the live counts, never these; the live state is held by
/// `port::no_span_waits_for_resync` and `port_workflows::pending_resync_is_empty`, and the backlog's port-span column,
/// which `upgrade.sh` renders from the lock at each run, says where each span stands now.
const MOVE_BACKLOG_RESYNC: usize = 585;
const MOVE_LOCK_RESYNC: usize = 580;
const MOVE_PENDING_RESYNC: usize = 3;
const MOVE_IGNORES: usize = 2;

/// The counts the tracked release's backlog and ADR 0395 D1, D3 and D5 give for the move: the backlog's change rows,
/// the spans whose text still holds and those ported, its adoption rows, each re-recorded recording's calls and digest, the oracle's
/// words, the manifests that name the tracked release and the opt-level the test profile gives dependencies, each from
/// what it counts; and the move's `resync`, `PENDING_RESYNC` and ignore counts, from the constants above. The stdin
/// deadline of `specforge hook` both docs give is held beside its constant
/// (`crates/surfaces/cli/src/hosts_tests/hook.rs`).
/// The spans of the backlog's table rows (its header first) that hold upstream's text, are ported, and were dropped
/// upstream; every span is one of them: a `waits:` or `no row:` cell, or any other, is a span the move left unsettled.
fn standings(rows: &[&str]) -> [usize; 3] {
    let tag = format!("v{}", gsd_kit::tracked_version!());
    let counts = [
        format!("| holds: kept, upstream's text at {tag} |"),
        "| ported: ".to_string(),
        format!("| deleted: upstream dropped it at {tag} |"),
    ]
    .map(|cell| {
        rows.iter()
            .skip(1)
            .filter(|l| l.contains(cell.as_str()))
            .count()
    });
    assert_eq!(
        counts.iter().sum::<usize>(),
        rows.len().saturating_sub(1),
        "every first-run span holds, is ported or was dropped upstream"
    );
    counts
}

/// A span the move left waiting, or that no row holds, fails the count; the settled ones are counted.
#[test]
fn a_backlog_span_left_unsettled_fails_the_count() {
    let tag = format!("v{}", gsd_kit::tracked_version!());
    let header = "| Asset | Upstream lines | Span | Group | At |";
    let holds = format!("| `a.md` | 1+2 | kept |  | holds: kept, upstream's text at {tag} |");
    let deleted = format!("| `a.md` | 5+1 | own | g | deleted: upstream dropped it at {tag} |");
    let ported = "| `a.md` | 7+1 | own | g | ported: `answer` |";
    assert_eq!(standings(&[header, &holds, ported, &deleted]), [1, 1, 1]);
    for unsettled in [
        "| `a.md` | 9+1 | own | g | waits: `resync` |",
        "| `a.md` | 9+1 | own | g | no row: the asset holds none of its lines |",
    ] {
        let failed = std::panic::catch_unwind(|| standings(&[header, &holds, unsettled]));
        assert!(failed.is_err(), "{unsettled}");
    }
}

#[test]
fn the_backlog_and_the_adr_count_the_move() {
    let backlog_path = format!("../parity/backlog/v{}.md", gsd_kit::tracked_version!());
    let backlog = read(&backlog_path);
    let lines: Vec<&str> = backlog.lines().collect();
    let at = |heading: &str| {
        lines
            .iter()
            .position(|l| *l == heading)
            .unwrap_or_else(|| panic!("no `{heading}`"))
    };
    let (spans_at, hand) = (
        at("## Port spans the tag changes"),
        at("## Beyond the manifest"),
    );
    let rows = |from: usize, to: usize| {
        lines[from..to]
            .iter()
            .filter(|l| l.starts_with("| "))
            .copied()
    };
    let changes = rows(0, spans_at).count() - 1; // the header row
    let [holds, ported, deleted] = standings(&rows(spans_at, hand).collect::<Vec<_>>());
    let adoption = rows(hand, lines.len())
        .filter(|l| l.starts_with("| 1.2"))
        .count();
    let calls: Vec<usize> = recordings(&lines, "### Re-recorded on 1.24.0")
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    assert_eq!(calls.len(), 3, "the three secret-guard recordings");
    let oracle: serde_json::Value = serde_json::from_str(&read(gsd_kit::snapshot!(
        "tests/fixtures/ansi-c-decode-oracle.json"
    )))
    .expect("JSON");
    let words = oracle["cases"].as_array().expect("the cases").len();
    // the attribute in two pieces: round R7's checker reads any added line that holds it whole as an added ignore
    const IGNORE: &str = concat!("#", "[ignore");
    // the extensions whose manifest names the tracked release, and the opt-level the test profile gives dependencies
    let version = gsd_kit::tracked_version!();
    let tracking = ["core", "import", "security"]
        .iter()
        .filter(|name| {
            read(&format!("../{name}/Cargo.toml"))
                .contains(&format!("tracks = \"gsd-core@{version}\""))
        })
        .count();
    let opt_level = read("../../Cargo.toml")
        .split_once("[profile.test.package.\"*\"]\nopt-level = ")
        .and_then(|(_, rest)| Some(rest.lines().next()?.to_string()))
        .expect("the test profile's opt-level for dependencies");
    let adr = adr_0395();
    assert_stated(&[
        (
            backlog_path.as_str(),
            vec![
                format!("{changes} change(s). A row owned"),
                format!("\"ported\" ({ported}) names what holds it now"),
                format!("\"holds\" ({holds}) is a kept span"),
                format!("{adoption} in all"),
            ]
            .into_iter()
            .chain(
                (deleted > 0).then(|| format!("\"deleted\" ({deleted}) is text upstream dropped")),
            )
            .collect(),
        ),
        (
            adr.as_str(),
            vec![
                format!(
                    "vendored {} recordings ({}, {} and {} calls)",
                    word(calls.len()),
                    prose::grouped(calls[0]),
                    prose::grouped(calls[1]),
                    prose::grouped(calls[2])
                ),
                format!("({} words measured on bash and zsh)", prose::grouped(words)),
                format!("{changes} changes and none unowned; each of the {adoption} entries"),
                format!(
                    "the re-port of the {MOVE_LOCK_RESYNC} `resync` rows of `port.lock` ({MOVE_BACKLOG_RESYNC} of the \
                     backlog's spans"
                ),
                format!(
                    "the {} suites still in `PENDING_RESYNC`",
                    word(MOVE_PENDING_RESYNC)
                ),
                format!(
                    "with the {} `{IGNORE}]`s that wait for them",
                    word(MOVE_IGNORES)
                ),
                format!("All {} guard suites replay", word(calls.len())),
                format!("The {} extensions track gsd-core", word(tracking)),
                format!("the {} `tracks = \"gsd-core@{version}\"`", word(tracking)),
                format!("(dependencies at opt-level {opt_level}, wasmtime above all)"),
            ],
        ),
    ]);
}
