//! The planner's stall watch: each watch cycle is one `specforge wait` call, since each host Bash call is a new shell,
//! and its activity is the files a planner writes: `.spec` files, or the outline planner's outline.

use regex::Regex;

#[path = "common/asset_code.rs"]
mod asset_code;
#[path = "common/command_word.rs"]
mod command_word;
#[path = "common/files.rs"]
mod files;
#[path = "common/ledger.rs"]
mod ledger;
#[path = "common/specforge_only.rs"]
mod specforge_only;

use asset_code::{assets_under, code_of, fenced_code};

/// Every asset as `(path under assets/, its lines after the header)`.
fn every_asset() -> Vec<(String, Vec<String>)> {
    assets_under("assets")
}

/// Each `(asset, function)` where an asset's code names a shell function another asset defines.
fn functions_called_across_assets() -> Vec<(String, String)> {
    let assets = every_asset();
    let mut defined = Vec::new();
    for (path, lines) in &assets {
        for name in specforge_only::functions([&lines[..]]) {
            defined.push((path.clone(), name));
        }
    }
    let mut found = Vec::new();
    for (path, lines) in &assets {
        let code = code_of(lines);
        for (home, name) in &defined {
            let word = Regex::new(&format!(r"\b{name}\b")).expect("a regex");
            if home != path && code.iter().any(|(_, text)| word.is_match(text)) {
                found.push((path.clone(), name.clone()));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// A shell function is called only in the asset that defines it: each host Bash call is a new shell, so a function
/// defined in another file's block is `command not found` (exit 127) where it is called.
#[test]
fn a_shell_function_is_called_only_in_the_asset_that_defines_it() {
    let found = functions_called_across_assets();
    assert!(
        found.is_empty(),
        "called where another asset defines it: {found:?}"
    );
}

/// The assets the planner's stall watch is described and run in.
const STALL_WATCH_ASSETS: [&str; 3] = [
    "gsd-core/workflows/plan-phase/steps/stall-detection-helpers.md",
    "gsd-core/workflows/plan-phase.md",
    "gsd-core/workflows/plan-phase/steps/chunked-planning-mode.md",
];

/// The stall watch's lines: the fenced `specforge wait --changed` lines of the helpers, and each line of the watch's
/// assets that names the watch and a phase-directory glob.
fn stall_watch_lines() -> (Vec<String>, Vec<String>) {
    let assets = every_asset();
    let lines_of = |want: &str| {
        &assets
            .iter()
            .find(|(path, _)| path == want)
            .unwrap_or_else(|| panic!("no asset {want}"))
            .1
    };
    let waits = fenced_code(lines_of(STALL_WATCH_ASSETS[0]))
        .into_iter()
        .filter(|(_, code)| code.contains("specforge wait") && code.contains("--changed"))
        .map(|(_, code)| code.to_string())
        .collect();
    let watch = Regex::new(r"gsd_stall_watch|watch cycle").expect("a regex");
    let mut globbed = Vec::new();
    for asset in STALL_WATCH_ASSETS {
        for (n, line) in lines_of(asset).iter().enumerate() {
            if watch.is_match(line) && (line.contains("PHASE_DIR") || line.contains("-PLAN.md")) {
                globbed.push(format!("{asset}:{}", n + 2));
            }
        }
    }
    (waits, globbed)
}

/// The stall watch watches the files a planner writes: GSD on SpecForge writes plans as entities in `.spec` files, and
/// the chunked outline planner only its outline, a temp file. So there are two watch cycles, one `specforge wait
/// --changed` each, and no line of the watch names a phase-directory glob.
#[test]
fn the_stall_watch_watches_the_spec_files() {
    let (waits, globbed) = stall_watch_lines();
    assert_eq!(waits.len(), 2, "{waits:?}");
    assert!(waits[0].contains("--changed '**/*.spec'"), "{waits:?}");
    assert!(
        waits[1].contains("--changed '.specforge/tmp/gsd-outline-*.md'"),
        "{waits:?}"
    );
    assert!(globbed.is_empty(), "{globbed:?}");
}

/// v1.24 #49 (upstream #5182): the watch takes a spawn as returned only from its real return or from the graph. A host
/// output file (`{outputFile}`, Claude Code's subagent transcript) already holds the agent's prompt and definition,
/// which quote every marker, so a marker read there proves nothing; no watch asset reads one. The marker counts only
/// at the start of a line of the agent's final message, and the planner's plans are read from the graph.
#[test]
fn the_stall_watch_waits_for_a_real_return() {
    let assets = every_asset();
    let lines_of = |want: &str| {
        &assets
            .iter()
            .find(|(path, _)| path == want)
            .unwrap_or_else(|| panic!("no asset {want}"))
            .1
    };
    let mut reads = Vec::new();
    for asset in STALL_WATCH_ASSETS {
        for (n, line) in lines_of(asset).iter().enumerate() {
            if line.contains("{outputFile}") {
                reads.push(format!("{asset}:{}: {}", n + 2, line.trim()));
            }
        }
    }
    assert!(
        reads.is_empty(),
        "the watch reads a host output file, where a quoted marker matches:\n{}",
        reads.join("\n")
    );
    let helpers = lines_of(STALL_WATCH_ASSETS[0]).join("\n");
    for (what, needle) in [
        (
            "where a marker counts",
            "at the start of a line of the agent's final message",
        ),
        (
            "that a marker quoted in a file does not",
            "a marker quoted in a file never counts",
        ),
        (
            "the planner's plans from the graph",
            "specforge query \"$PHASE_ID\" --kinds plan",
        ),
    ] {
        assert!(
            helpers.contains(needle),
            "the helpers do not say {what}: {needle}"
        );
    }
}

/// The plan checker records its verdicts (W311, W313, W315, W316 on each plan it judges) in the plans' `.spec` files,
/// so the watch sees it active; a verdict lands per plan and none says it has finished, so its final message stays
/// its only completion signal. No asset may give the false reason that it records nothing in the graph.
#[test]
fn the_plan_checker_is_watched_for_its_return_though_it_records_verdicts() {
    let mut false_claims = Vec::new();
    for (path, lines) in every_asset() {
        for (n, line) in lines.iter().enumerate() {
            if line.contains("records nothing in the graph") {
                false_claims.push(format!("{path}:{}: {}", n + 2, line.trim()));
            }
        }
    }
    assert!(
        false_claims.is_empty(),
        "the plan checker records its verdicts in the graph:\n{}",
        false_claims.join("\n")
    );
    let helpers = assets_under("assets")
        .into_iter()
        .find(|(path, _)| path == STALL_WATCH_ASSETS[0])
        .expect("the helpers")
        .1
        .join(" ");
    for needle in ["specforge gsd record-verdict", "none says it has finished"] {
        assert!(helpers.contains(needle), "the helpers do not say: {needle}");
    }
}
