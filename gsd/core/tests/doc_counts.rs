//! The counts the program's docs state about what `@gsd/core` declares (WR-D01's rule: a number in prose comes from
//! a source a test checks, or it leaves the prose). Each statement is read with its whitespace flattened, so a line
//! break does not hide it, and is held to the declaration `MockHost` reads: a change of what is declared that leaves a
//! doc stale fails here.

use std::path::Path;

use gsd_core::build;
use specforge_extension_sdk::SettingsItem;
use specforge_extension_sdk::testing::MockHost;

/// The English words for the counts a doc states in words, by value.
#[rustfmt::skip]
const WORDS: [&str; 21] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen", "twenty",
];

fn word(n: usize) -> &'static str {
    WORDS
        .get(n)
        .copied()
        .unwrap_or_else(|| panic!("no word for {n}"))
}

/// `word(n)` with its first letter upper case, as a sentence starts it.
fn capital(n: usize) -> String {
    let w = word(n);
    w[..1].to_uppercase() + &w[1..]
}

/// `text` with every run of whitespace one space, so a statement reads the same wherever its lines break.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    flat(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

/// Each `(doc, statements)` pair: every statement stands in the doc.
fn assert_stated(places: &[(&str, Vec<String>)]) {
    let mut missing = Vec::new();
    for (doc, statements) in places {
        let text = read(doc);
        missing.extend(
            statements
                .iter()
                .filter(|s| !text.contains(s.as_str()))
                .map(|s| format!("{doc}: \"{s}\"")),
        );
    }
    assert!(
        missing.is_empty(),
        "stated nowhere:\n{}",
        missing.join("\n")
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
    ]);
}
