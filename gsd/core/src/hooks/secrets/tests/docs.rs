//! The secret guard's limits as the docs state them: each count ACCEPTANCE's divergences, the v1.24.0 backlog's
//! adoption rows and ADR 0395 D4 give for a limit is the constant that sets it, named here. The docs are read when the
//! test runs, so a doc edit is judged without a rebuild.

// the reader modules by their full path: `tests` has its own `rereaders` and `written`
use crate::hooks::secrets::{
    MAX_COMMAND_LENGTH, names, params, rereaders, shell, written, zsh_math,
};

use super::limits::SWEPT;

/// `text` with every run of whitespace one space, so a statement reads the same wherever its lines break.
pub(super) fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

const WORDS: [&str; 6] = ["zero", "one", "two", "three", "four", "five"];

/// `n` with a comma between each group of three digits, as the ADR writes a large count.
pub(super) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The statements whose counts are the limits, by doc; every one must stand in its doc.
#[test]
fn the_docs_state_the_guards_limits() {
    let root = env!("CARGO_MANIFEST_DIR");
    let read = |path: &str| {
        let path = format!("{root}/{path}");
        flat(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")))
    };
    let (variants, levels) = (params::MAX_PARAM_VARIANTS, params::MAX_PARAM_LEVELS);
    let script_variants = params::MAX_SCRIPT_VARIANTS;
    let (word_kib, variant_mb) = (
        params::MAX_PARAM_TEXT / 1024,
        params::MAX_PARAM_VARIANT_CHARS / 1_000_000,
    );
    let brace = names::MAX_GLOB_ALTERNATIVES;
    let ranges = names::MAX_BRACE_GROUPS;
    let expanded_mib = names::MAX_EXPANDED_BYTES >> 20;
    let (span, nesting) = (shell::MAX_SPAN_DEPTH, rereaders::MAX_NESTING_DEPTH);
    let nesting_w = WORDS[nesting];
    let tokens = shell::MAX_SCAN_TOKENS;
    let steps_mib = zsh_math::MAX_MATH_STEPS >> 20;
    let (appends, zdotdirs, handed_mib) = (
        written::MAX_APPENDS,
        written::MAX_ZDOTDIRS,
        written::MAX_HANDED >> 20,
    );
    let command_mib = MAX_COMMAND_LENGTH >> 20;
    let swept = SWEPT.len();
    let adr = {
        let dir = format!("{root}/../../docs/adr");
        let name = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with("0395-"))
            .expect("ADR 0395");
        read(&format!("../../docs/adr/{name}"))
    };
    let places = [
        (
            "ACCEPTANCE.md",
            read("../parity/ACCEPTANCE.md"),
            vec![
                format!("`secrets.rs`'s {command_mib} MiB limit counts bytes"),
                format!(
                    "a command nested past {span} `$( )` spans, a script or a started command nested past {nesting_w} levels"
                ),
                format!("whose reason says \"nested past {nesting} scripts\""),
                format!(
                    "split out of strings nested past {nesting_w}, whose reason says \"nests env -S strings past {nesting} levels\""
                ),
                format!("A command whose `$( )` spans nest past {span} is denied"),
                format!(
                    "expand to more than {variants} variants ({script_variants} for a script), nest past {levels} levels, or pass {word_kib} KiB of word or {variant_mb} MB of variants"
                ),
                format!("whose reason says \"expand to more than {variants} variants\""),
                format!("operand whose brace list expands past {brace} words is denied"),
                format!(
                    "A word past {brace} expansions or {ranges} letter ranges, or a command whose expansions pass {expanded_mib} MiB"
                ),
                format!("The secret guard's scan budget counts tokens: {tokens} across"),
                format!("and the readers' {steps_mib} MiB of steps"),
                format!("size of the {} scripts is denied", WORDS[swept]),
                format!(
                    "({appends} appends to one file, {zdotdirs} `ZDOTDIR` values or startup files, {handed_mib} MiB of written text"
                ),
            ],
        ),
        (
            "backlog/v1.24.0.md",
            read("../parity/backlog/v1.24.0.md"),
            vec![
                format!("a list past {brace} words is denied as `brace-list-too-complex`"),
                format!(
                    "a script nested past {nesting_w} levels is denied as `command-too-nested`"
                ),
                format!("past {variants} variants or {levels} levels the scan stops"),
                format!("nesting past {nesting_w} is denied as `command-too-nested`"),
            ],
        ),
        (
            "ADR 0395",
            adr,
            vec![
                format!(
                    "A word past {} variants or {levels} levels of `${{name:-word}}`",
                    grouped(variants)
                ),
                format!("brace list past {brace} words, is denied as too complex"),
                format!(
                    "(`MAX_SCAN_TOKENS`, raised to {} in phase 21)",
                    grouped(tokens)
                ),
                format!("sweeps {} scripts across the budget", WORDS[swept]),
            ],
        ),
    ];
    let missing: Vec<String> = places
        .iter()
        .flat_map(|(doc, text, statements)| {
            statements
                .iter()
                .filter(|s| !text.contains(s.as_str()))
                .map(move |s| format!("{doc}: \"{s}\""))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "stated nowhere:\n{}",
        missing.join("\n")
    );
}
