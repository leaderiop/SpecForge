//! The parity roster (D-r44-17): every item of the tracked gsd-core's inventory manifest, its 47 capabilities and its
//! configuration keys is accounted in one place, against one table of SpecForge's. Commands are compared by
//! `roster.rs`, configuration keys by `settings_roster.rs`; this file maps those families to their tables so the
//! whole snapshot is accounted together, and holds the tables of the rest.

#[path = "parity_roster/accept.rs"]
mod accept;
#[path = "parity_roster/assets.rs"]
mod assets;
#[allow(
    dead_code,
    reason = "a shared table: the acceptance counts read its classes, not their reasons"
)]
#[path = "parity_rules/cutover.rs"]
mod cutover;
#[allow(
    dead_code,
    reason = "a shared table: the acceptance counts read its kinds, not the test names"
)]
#[path = "parity_rules/evidence.rs"]
mod evidence;
#[path = "parity_roster/modules.rs"]
mod modules;
#[path = "common/prose.rs"]
mod prose;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use assets::{NOT_EMBEDDED, Why};
use gsd_core::agents::roster::AGENTS;
use gsd_core::hooks::roster::HOOK_ROSTER;
use gsd_core::prompts::asset_paths as paths;
use modules::{MODULES, Module};
use roster::{Owner, ROSTER};

#[path = "common/roster.rs"]
mod roster;
use serde_json::Value;

const MANIFEST: &str = include_str!(gsd_kit::snapshot!("INVENTORY-MANIFEST.json"));
const CAPABILITY_IDS: &str = include_str!(gsd_kit::snapshot!("capability-ids.json"));
const CONFIG_SCHEMA: &str = include_str!(gsd_kit::snapshot!("config-schema.manifest.json"));
const CAPABILITIES: &str = include_str!(gsd_kit::snapshot!("capabilities.json"));
const README: &str = include_str!("../../README.md");
const CONTRIBUTIONS: &str = include_str!("../contributions/README.md");

const EXTENSIONS: [&str; 6] = [
    "@gsd/ai",
    "@gsd/codebase",
    "@gsd/import",
    "@gsd/ops",
    "@gsd/security",
    "@gsd/ui",
];
const ASSET_FAMILIES: [&str; 6] = [
    "workflows",
    "references",
    "workflow_modes",
    "workflow_steps",
    "workflow_detail",
    "workflow_templates",
];

fn core_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn family(name: &str) -> Vec<String> {
    let manifest: Value = serde_json::from_str(MANIFEST).expect("the manifest");
    manifest["families"][name]
        .as_array()
        .unwrap_or_else(|| panic!("no family {name}"))
        .iter()
        .map(|v| v.as_str().expect("a name").to_string())
        .collect()
}

/// The manifest's ten families, in the order the manifest gives them.
fn families() -> Vec<String> {
    let manifest: Value = serde_json::from_str(MANIFEST).expect("the manifest");
    manifest["families"]
        .as_object()
        .expect("families")
        .keys()
        .cloned()
        .collect()
}

/// The path an embedded asset has for an item of `family`.
fn asset_path(family: &str, item: &str) -> String {
    let base = if family == "references" {
        "gsd-core/references/"
    } else {
        "gsd-core/workflows/"
    };
    format!("{base}{item}")
}

fn embedded() -> BTreeSet<&'static str> {
    paths().collect()
}

/// The agents the extensions own, from the contributions README's Agents table.
fn agent_owners() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let table = gsd_kit::markdown::tables(CONTRIBUTIONS)
        .into_iter()
        .find(|t| t.heading == "Agents" && t.header[0] == "Owner")
        .expect("the Agents table");
    for cells in table.rows.iter().filter(|c| c[0].starts_with("@gsd/")) {
        for (_, name) in gsd_kit::markdown::inline_code(&cells[1]) {
            assert!(
                out.insert(name.clone(), cells[0].clone()).is_none(),
                "{name} is in two rows"
            );
        }
    }
    out
}

/// How many rows of `MODULES` name `module`.
fn module_rows(module: &str) -> Vec<&'static str> {
    MODULES
        .iter()
        .filter(|(pattern, _)| match pattern.strip_suffix('*') {
            Some(prefix) => module.starts_with(prefix),
            None => *pattern == module,
        })
        .map(|(pattern, _)| *pattern)
        .collect()
}

/// `None` when `item` of `family` is accounted exactly once, else what is wrong.
fn unaccounted(family: &str, item: &str) -> Option<String> {
    let problem = |what: &str| Some(format!("{family}: {item}: {what}"));
    match family {
        "commands" => {
            let stem = item.strip_prefix("/gsd-").unwrap_or(item);
            (!ROSTER.iter().any(|(n, _)| *n == stem))
                .then(|| format!("{family}: {item}: no row of ROSTER"))
        }
        "agents" => {
            let base = item.strip_suffix(".compact").unwrap_or(item);
            let ours = AGENTS.iter().any(|a| a.id == base);
            match agent_owners().get(base).map(String::as_str) {
                Some("@gsd/core") if ours => None,
                Some("@gsd/core") => problem("owned by @gsd/core in the table but not in AGENTS"),
                Some(_) if ours => problem("in AGENTS but owned elsewhere in the table"),
                Some(_) => None,
                None => problem("no owner in the Agents table"),
            }
        }
        "hooks" => (!HOOK_ROSTER.iter().any(|(f, _)| *f == item))
            .then(|| format!("{family}: {item}: no row of HOOK_ROSTER")),
        "cli_modules" => match module_rows(item).len() {
            1 => None,
            0 => problem("no row of MODULES"),
            n => problem(&format!("{n} rows of MODULES: {:?}", module_rows(item))),
        },
        f if ASSET_FAMILIES.contains(&f) => {
            let is_embedded = embedded().contains(asset_path(f, item).as_str());
            let listed = NOT_EMBEDDED
                .iter()
                .filter(|(fam, i, _)| *fam == f && *i == item)
                .count();
            match (is_embedded, listed) {
                (true, 0) | (false, 1) => None,
                (false, 0) => problem("neither embedded nor in NOT_EMBEDDED"),
                (true, _) => problem("embedded and in NOT_EMBEDDED"),
                (false, _) => problem("twice in NOT_EMBEDDED"),
            }
        }
        other => Some(format!("no table for the family {other}")),
    }
}

#[test]
fn every_inventory_family_is_accounted() {
    let names = families();
    assert_eq!(names.len(), 10, "{names:?}");
    for name in names {
        for item in family(&name) {
            if let Some(why) = unaccounted(&name, &item) {
                panic!("{why}");
            }
        }
    }
}

#[test]
fn commands_match_the_snapshot() {
    let theirs = family("commands");
    let mut ours: Vec<String> = ROSTER.iter().map(|(n, _)| format!("/gsd-{n}")).collect();
    ours.sort();
    let mut theirs = theirs;
    theirs.sort();
    assert_eq!(ours, theirs);
}

#[test]
fn agents_match_the_snapshot() {
    let all = family("agents");
    let base: BTreeSet<&str> = all
        .iter()
        .filter(|a| !a.ends_with(".compact"))
        .map(String::as_str)
        .collect();
    let compact: BTreeSet<&str> = all
        .iter()
        .filter_map(|a| a.strip_suffix(".compact"))
        .collect();
    assert_eq!((all.len(), base.len(), compact.len()), (65, 36, 29));
    let owners = agent_owners();
    assert_eq!(owners.len(), 36, "the table totals 36");
    let core: BTreeSet<&str> = owners
        .iter()
        .filter(|(_, o)| *o == "@gsd/core")
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(
        core,
        AGENTS.iter().map(|a| a.id).collect::<BTreeSet<_>>(),
        "the 15 core agents"
    );
    // every base name has one owner, and a compact name follows its base
    assert_eq!(
        owners.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        base
    );
    assert!(compact.is_subset(&base));
    // a core agent with a compact body upstream ships one
    for agent in AGENTS {
        assert_eq!(
            agent.compact.is_some(),
            compact.contains(agent.id),
            "{}",
            agent.id
        );
    }
    // the table's owners are the extensions
    for owner in owners.values() {
        assert!(
            *owner == "@gsd/core" || EXTENSIONS.contains(&owner.as_str()),
            "{owner}"
        );
    }
}

#[test]
fn hooks_match_the_snapshot() {
    let theirs: Vec<String> = family("hooks");
    let ours: Vec<&str> = HOOK_ROSTER.iter().map(|(f, _)| *f).collect();
    assert_eq!(ours, theirs.iter().map(String::as_str).collect::<Vec<_>>());
}

#[test]
fn prompt_assets_match_the_snapshot() {
    let mut items = 0;
    let mut not_embedded = 0;
    for fam in ASSET_FAMILIES {
        for item in family(fam) {
            items += 1;
            let path = asset_path(fam, &item);
            if !embedded().contains(path.as_str()) {
                not_embedded += 1;
            }
        }
    }
    assert_eq!((items, not_embedded, NOT_EMBEDDED.len()), (306, 82, 82));
    let seen: BTreeSet<(&str, &str)> = NOT_EMBEDDED.iter().map(|(f, i, _)| (*f, *i)).collect();
    assert_eq!(seen.len(), NOT_EMBEDDED.len(), "a row twice");
    let commands: BTreeSet<&str> = ROSTER
        .iter()
        .filter(|(_, o)| *o == Owner::CoreCommand)
        .map(|(n, _)| *n)
        .collect();
    for (fam, item, why) in NOT_EMBEDDED {
        assert!(
            family(fam).contains(&item.to_string()),
            "{fam}: {item} is not upstream's"
        );
        assert_eq!(why_is_sound(why, &commands), Ok(()), "{item}");
    }
}

/// Whether a `NOT_EMBEDDED` row's disposition holds: its extension is one, its command is a core command, its reason
/// is a sentence.
fn why_is_sound(why: &Why, commands: &BTreeSet<&str>) -> Result<(), String> {
    match why {
        Why::Owned(ext) if !EXTENSIONS.contains(ext) => Err(format!("no extension {ext}")),
        Why::Command(name) if !commands.contains(name) => Err(format!("no core command {name}")),
        Why::NotApplicable(reason) | Why::Later(reason) if reason.len() <= 30 => {
            Err(format!("no reason: {reason}"))
        }
        _ => Ok(()),
    }
}

/// A later row says why it waits, as a not-applicable row does, and ACCEPTANCE counts it named and not built.
#[test]
fn a_later_row_says_why() {
    let commands = BTreeSet::new();
    let reason = "waits for a later round, soon.";
    assert_eq!(reason.len(), 30);
    let short = Why::Later(reason);
    assert!(why_is_sound(&short, &commands).is_err());
    let said = Why::Later("the advisor pre-filter capability waits for its round");
    assert_eq!(why_is_sound(&said, &commands), Ok(()));
    assert_eq!(accept::column(&said), 4, "named and not built");
}

#[test]
fn cli_modules_match_the_snapshot() {
    let modules = family("cli_modules");
    assert_eq!(modules.len(), 309);
    let owned: BTreeSet<&str> = EXTENSIONS.into_iter().collect();
    let mut uncited = Vec::new();
    for (pattern, module) in MODULES {
        assert!(
            modules.iter().any(|m| module_rows(m).contains(pattern)),
            "{pattern} names no module"
        );
        match module {
            Module::Ported(file) => {
                assert!(core_dir().join(file).is_file(), "{pattern}: {file}");
                // The file's `//!` header says it ports the module: a row pointed at another file fails.
                let text = std::fs::read_to_string(core_dir().join(file)).expect("a source file");
                let header: String = text
                    .lines()
                    .take_while(|l| l.starts_with("//!") || l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                if !header_names(&header, pattern) {
                    uncited.push(format!("{pattern} -> {file}"));
                }
            }
            Module::Host(command) => {
                assert!(command.starts_with("specforge "), "{pattern}: {command}")
            }
            Module::Owned(ext) => assert!(owned.contains(ext), "{pattern}: {ext}"),
            Module::NotApplicable(reason) => assert!(reason.len() > 30, "{pattern}: a reason"),
        }
    }
    assert!(
        uncited.is_empty(),
        "{} Ported rows whose file's header does not name the module:\n{}",
        uncited.len(),
        uncited.join("\n")
    );
    // no prefix row shadows an exact row: a module has one row
    for module in &modules {
        assert_eq!(
            module_rows(module).len(),
            1,
            "{module}: {:?}",
            module_rows(module)
        );
    }
}

/// The capability names the README's table lands.
fn readme_capabilities() -> Vec<String> {
    gsd_kit::markdown::tables(README)
        .into_iter()
        .find(|t| t.heading == "GSD capabilities, one by one")
        .expect("the capabilities table")
        .rows
        .iter()
        .flat_map(|cells| {
            cells[0]
                .split(',')
                .map(|n| n.trim().to_string())
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn capabilities_match_the_snapshot() {
    let ids: Vec<String> = serde_json::from_str(CAPABILITY_IDS).expect("capability ids");
    assert_eq!(ids.len(), 47);
    let mut rows = readme_capabilities();
    rows.sort();
    assert_eq!(
        rows, ids,
        "every capability in one README row, and no extra"
    );
}

#[test]
fn config_keys_match_the_snapshot() {
    let schema: Value = serde_json::from_str(CONFIG_SCHEMA).expect("schema");
    let capabilities: Value = serde_json::from_str(CAPABILITIES).expect("capabilities");
    let mut keys: BTreeSet<&str> = schema["validKeys"]
        .as_array()
        .expect("validKeys")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    keys.extend(
        capabilities
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str),
    );
    // `settings_roster.rs` accounts each of them: declared, owned elsewhere or not applicable
    assert_eq!(keys.len(), 228);
}

/// Whether `header` names the module `pattern` (`phase.cjs`, or a prefix row `profile*`) as a whole file name: the
/// file name stands at a word start (after a space, `/`, a backtick or a comma) and, for an exact row, ends there too
/// (a substring matched prose words and other modules).
fn header_names(header: &str, pattern: &str) -> bool {
    let (stem, prefix) = match pattern.strip_suffix('*') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    header.match_indices(stem).any(|(at, _)| {
        let before = header[..at].chars().next_back();
        let after = header[at + stem.len()..].chars().next();
        before.is_none_or(|c| matches!(c, ' ' | '/' | '`' | ',' | '(' | '\n'))
            && (prefix
                || after.is_none_or(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))))
    })
}

#[test]
fn a_header_names_a_module_as_a_whole_file_name() {
    let header = concat!(
        "//! Ported from gsd-core v",
        gsd_kit::tracked_version!(),
        " bin/lib/state.cjs and phase.cjs, MIT; the phase of a plan"
    );
    assert!(header_names(header, "phase.cjs") && header_names(header, "state.cjs"));
    assert!(!header_names(header, "verify.cjs") && !header_names(header, "phas.cjs"));
    assert!(
        !header_names("//! the phase.cjsx file", "phase.cjs")
            && !header_names("//! the phase-id.cjs", "phase.cjs")
    );
    assert!(header_names("//! ports phase.cjs.", "phase.cjs"));
    assert!(header_names(
        "//! Ported from profile-output.cjs",
        "profile*"
    ));
    assert!(
        !header_names("//! a profile of the user", "profile.cjs")
            && !header_names("//! the phase of it", "phase.cjs")
    );
}

const ACCEPTANCE: &str = include_str!("../../parity/ACCEPTANCE.md");
const PARITY_README: &str = include_str!("../../parity/README.md");

#[test]
fn the_acceptance_counts_match() {
    let by: BTreeMap<String, usize> = families()
        .into_iter()
        .map(|f| (f.clone(), family(&f).len()))
        .collect();
    assert_eq!(by["commands"], ROSTER.len());
    assert_eq!(by["hooks"], HOOK_ROSTER.len());
    assert_eq!(by["cli_modules"], 309);
    let assets: usize = ASSET_FAMILIES.iter().map(|f| by[*f]).sum();
    assert_eq!(assets, 306);
    assert_eq!(by["agents"], 65);
    assert_eq!(by.values().sum::<usize>(), 72 + 65 + 29 + 309 + 306);
    let rows: [(&str, accept::Counts); 9] = [
        ("Commands", accept::commands()),
        ("Agents", accept::agents()),
        ("Hooks", accept::hooks()),
        ("Capabilities", accept::capabilities()),
        ("Workflows and references", accept::assets()),
        ("CLI modules", accept::cli_modules()),
        ("Config keys", accept::config_keys()),
        ("Gate-cutover verdicts", accept::gate_cutover()),
        ("Codes", accept::codes()),
    ];
    for (name, computed) in rows {
        assert_eq!(
            accept::row(ACCEPTANCE, name),
            computed,
            "{name}: ACCEPTANCE.md against the tables"
        );
    }
    // the totals the plan names
    assert_eq!(accept::hooks(), [29, 16, 0, 11, 2]);
    assert_eq!(accept::capabilities(), [47, 17, 11, 0, 19]);
    assert_eq!(accept::gate_cutover(), [171, 93, 51, 14, 13]);
    assert_eq!(accept::codes(), [77, 77, 0, 0, 0]);
    assert_eq!(accept::config_keys()[0], 228);
}

/// Each family's "Where" file in ACCEPTANCE.md exists.
#[test]
fn each_acceptance_where_path_exists() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut checked = 0;
    let table = gsd_kit::markdown::tables(ACCEPTANCE)
        .into_iter()
        .find(|t| t.header[..2] == ["Family", "Total"])
        .expect("the family table");
    for cells in &table.rows {
        let where_ = cells.get(6).map_or("", String::as_str);
        let (_, path) = gsd_kit::markdown::inline_code(where_)
            .into_iter()
            .next()
            .expect("a `path` in Where");
        assert!(root.join(&path).is_file(), "{path}: no such file");
        // the Capabilities counts are parsed from the program README's capability table: the row names that file
        if cells[0] == "Capabilities" {
            let named = std::fs::read_to_string(root.join(&path)).expect("readable");
            assert_eq!(
                named, README,
                "{path}: not the README the capability table is parsed from"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 9);
}

#[test]
fn the_program_docs_shell_blocks_parse() {
    for (name, doc) in [
        ("ACCEPTANCE.md", ACCEPTANCE),
        ("parity/README.md", PARITY_README),
    ] {
        let mut blocks = 0;
        for fence in gsd_kit::markdown::fences(doc) {
            if !matches!(fence.language.as_str(), "sh" | "bash") {
                continue;
            }
            let body = &fence.text;
            blocks += 1;
            let out = std::process::Command::new("bash")
                .arg("-n")
                .arg("-c")
                .arg(body)
                .output()
                .expect("bash");
            assert!(
                out.status.success(),
                "{name}: {body}\n{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        assert!(
            blocks > 0 || name == "parity/README.md",
            "{name} has no shell block"
        );
    }
}

/// The counts ACCEPTANCE's prose and both READMEs quote, each from the table, directory or recording it counts: the
/// hooks and config keys of the family table, the codes whose silent evidence is the unedited twin, the gate-cutover
/// verdicts no twin reproduces (and security's), the commands and agents of the extensions not in the program, the
/// goldens, the hook-case recordings and the install files pinned by digest only.
#[test]
fn the_docs_quote_the_counts_of_the_tables() {
    use cutover::{Class, GATE_CUTOVER};
    use evidence::{Evidence, RULE_EVIDENCE};
    let parity = Path::new(env!("CARGO_MANIFEST_DIR")).join("../parity");
    let names = |dir: &Path| -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        out.sort();
        out
    };
    let hooks = accept::hooks();
    let keys = accept::config_keys();
    let version = gsd_kit::tracked_version!();
    let cut = |f: fn(&Class) -> bool| GATE_CUTOVER.iter().filter(|(_, c)| f(c)).count();
    let not_reproduced = cut(|c| matches!(c, Class::NotReproduced(_)));
    let diverges = cut(|c| matches!(c, Class::Diverges(_)));
    let security_verdicts = cut(|c| matches!(c, Class::Owned(o) if *o == "@gsd/security"));
    let twin_silent = RULE_EVIDENCE
        .iter()
        .filter(|(_, e)| {
            matches!(e, Evidence::Tests { silent, .. } if *silent == "the_clean_twin_is_silent_for_the_unjudged_codes")
        })
        .count();
    let commands = |ext: &'static str| {
        ROSTER
            .iter()
            .filter(|(_, o)| *o == Owner::Extension(ext))
            .count()
    };
    let (ops, codebase, ai, ui) = (
        commands("@gsd/ops"),
        commands("@gsd/codebase"),
        commands("@gsd/ai"),
        commands("@gsd/ui"),
    );
    // the agents of the four, by the Agents table of contributions/README.md (`roster.rs` holds it to the snapshot)
    let agents: usize = gsd_kit::markdown::tables(CONTRIBUTIONS)
        .into_iter()
        .find(|t| t.header[..2] == ["Owner", "Agents"])
        .expect("the Agents table")
        .rows
        .iter()
        .filter(|cells| {
            ["@gsd/ops", "@gsd/codebase", "@gsd/ai", "@gsd/ui"].contains(&cells[0].as_str())
        })
        .map(|cells| gsd_kit::markdown::inline_code(&cells[1]).len())
        .sum();
    // the taskboard goldens as the scenario check counts them (`reports/` holds tool reports); the vault's are the
    // `.json` the security scenario compares (its `junit.xml` is a tool report)
    let taskboard = names(&parity.join("goldens/taskboard"))
        .iter()
        .filter(|n| *n != "reports")
        .count();
    let vault = names(&parity.join("goldens/vault"))
        .iter()
        .filter(|n| n.ends_with(".json"))
        .count();
    let recordings = names(Path::new(gsd_kit::snapshot!("hook-cases")));
    let guard = recordings
        .iter()
        .filter(|n| n.starts_with("gsd-secret-read-guard"))
        .count();
    let injection = recordings.len() - guard;
    // the Codex and Cursor agents and skills: in `tree.json`, by bytes and digest, and in no full-text golden
    let mut pinned = 0;
    for host in ["codex", "cursor"] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/install")
            .join(host);
        let tree: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("tree.json")).expect("tree.json"),
        )
        .expect("JSON");
        let full = names(&dir);
        for path in tree.as_object().expect("an object").keys() {
            if path.contains("/agents/") || path.contains("/skills/") {
                let file = path.rsplit('/').next().expect("a name");
                assert!(
                    !full.iter().any(|n| n == file),
                    "{host}: {path} has a full-text golden"
                );
                pinned += 1;
            }
        }
    }
    // read when the test runs, so a doc edit is judged without a rebuild
    let doc = |path: &str| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let (acceptance, readme, readme_core) = (
        doc("../parity/ACCEPTANCE.md"),
        doc("../README.md"),
        doc("README.md"),
    );
    prose::assert_stated(&[
        (
            "ACCEPTANCE.md",
            &acceptance,
            vec![
                format!(
                    "The \"silent\" evidence of {twin_silent} of the {} built codes",
                    RULE_EVIDENCE.len()
                ),
                format!(
                    "{} gate-cutover verdicts are divergences",
                    prose::capital(diverges)
                ),
                format!("The {not_reproduced} other unreached verdicts are named in"),
                format!(
                    "A black-box twin for the {} verdicts above",
                    not_reproduced + diverges
                ),
                format!("Gate-cutover verdicts of security: {security_verdicts}."),
                format!(
                    "{} commands (ops {ops}, codebase {codebase}, ai {ai}, ui {ui}), {agents} agents",
                    ops + codebase + ai + ui
                ),
                format!("the taskboard goldens ({taskboard})"),
                format!("the security vault goldens ({vault})"),
                format!(
                    "The secret-read guard's {} hook-case recordings are {version}'s",
                    prose::word(guard)
                ),
                format!("its {} suites replay and account", prose::word(guard)),
                format!("the {} injection recordings are", prose::word(injection)),
                format!("the Codex and Cursor agents and skills ({pinned} files)"),
            ],
        ),
        (
            "README.md",
            &readme,
            vec![format!("hooks are {} of {}", hooks[1], hooks[0])],
        ),
        (
            "core/README.md",
            &readme_core,
            vec![
                format!("hooks are {} of {} upstream items", hooks[1], hooks[0]),
                format!(
                    "the {} core keys of gsd-core {version}'s {}",
                    keys[1], keys[0]
                ),
            ],
        ),
    ]);
}
