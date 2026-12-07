//! The text re-ports of the references: where the TDD reference keeps the RED record (v1.21-v1.22 row 86, upstream
//! #6311), how smart discuss decides reversible questions (v1.21-v1.22 row 11) and the advisor caveats of the model
//! profiles (v1.23 row 39).

use super::{files, rendered};

const TDD: &str = "gsd-core/references/tdd.md";

/// The embedded text of the reference `path`, as `specforge gsd reference <path>` serves it.
fn reference(path: &str) -> &'static str {
    gsd_core::prompts::asset(path).unwrap_or_else(|| panic!("{path} is not embedded"))
}

/// Upstream's red-evidence classifier, which `@gsd/core` does not have: its command, its verdict and its
/// per-worktree evidence directory.
const NO_CLASSIFIER: [&str; 4] = [
    "tdd-red-evidence",
    "RED_EVIDENCE_OK",
    ".gsd/tdd-evidence",
    "red-evidence pass",
];

/// v1.22 #86 (upstream #6311): the RED record and every report copied beside it go to a place git ignores, the
/// extension's state directory (`specforge init` lists `.specforge/` in `.gitignore`), so evidence is never committed by
/// accident. No `@gsd/core` pass reads the record, so no asset says `specforge check` classifies it, and every
/// `gsd/` code the TDD reference names is one `@gsd/core` declares.
#[test]
fn tdd_records_red_evidence_in_an_ignored_place() {
    let tdd = reference(TDD);
    assert!(
        tdd.contains("`.specforge/state/gsd__core/tdd-evidence/{phase}-{plan}/`"),
        "{TDD} names no git-ignored place for the RED record"
    );
    let codes: Vec<String> = gsd_core::codes::CODES
        .iter()
        .map(|c| format!("gsd/{}", c.id))
        .collect();
    for (at, _) in tdd.match_indices("gsd/") {
        let named: String = tdd[at..].chars().take(8).collect();
        if named[4..].starts_with(['E', 'W', 'I']) {
            assert!(
                codes.contains(&named),
                "{TDD} names {named}, which @gsd/core does not declare"
            );
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut hits = Vec::new();
    for dir in ["assets", "../security/assets"] {
        let base = root.join(dir);
        for path in files::under(&base) {
            if path.extension().is_some_and(|e| e == "md") {
                let rel = path.strip_prefix(&base).expect("under the base");
                let text = std::fs::read_to_string(&path).expect("an asset");
                for (n, line) in text.lines().enumerate() {
                    let checked = line.contains("specforge check")
                        && (line.contains("INVALID_RED")
                            || line.to_lowercase().contains("red evidence")
                            || line.contains("red-evidence"));
                    if checked || NO_CLASSIFIER.iter().any(|p| line.contains(p)) {
                        hits.push(format!("{}:{}: {}", rel.display(), n + 1, line.trim()));
                    }
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "names a red-evidence check @gsd/core does not run:\n{}",
        hits.join("\n")
    );
}

const SMART_DISCUSS: &str = "gsd-core/references/autonomous-smart-discuss.md";

/// v1.21-v1.22 #11 (upstream smart discuss): autonomous's smart discuss classifies each grey-area question. A
/// cheap-to-undo technical one is decided without a prompt, recorded as a `decision` rated `reversible` and listed to
/// the user; a hard-to-reverse one is asked with a recommendation; a product question is asked neutrally. No choice
/// is written into a CONTEXT.md or DISCUSSION-LOG.md file: each is an entity. The command's promise that autonomous
/// pauses only for hard-to-reverse and preference grey areas holds against the reference.
#[test]
fn smart_discuss_decides_reversible_choices_and_records_them() {
    for (host, text) in rendered("autonomous") {
        assert!(
            text.contains(SMART_DISCUSS),
            "autonomous on {host}: its smart discuss step names no {SMART_DISCUSS}"
        );
    }
    let smart = reference(SMART_DISCUSS);
    for said in [
        "## Sub-step 3.5: Classify Each Question",
        "| Decide autonomously: take the candidate answer. Show it in the one informational \"Decided autonomously\" block, with no prompt. |",
        "### Decided autonomously block",
        "with `--autonomous true` added to its `specforge new decision` line, `--reversibility reversible` and its `--rationale` the one-clause reason undoing it is cheap",
        "--kinds decision --pick '.nodes[fields.autonomous=true].id'",
        "({auto_count} decided autonomously)",
        "### Hard-to-reverse questions",
        "### Preference questions",
        "Neutral means: no `Recommended` label in any option label or description, no pre-selection",
    ] {
        assert!(
            smart.contains(said),
            "{SMART_DISCUSS} does not say {said:?}"
        );
    }
    for file in ["-CONTEXT.md", "DISCUSSION-LOG.md"] {
        assert!(
            !smart.contains(file),
            "{SMART_DISCUSS} writes a {file} file, not entities"
        );
    }
    let command = reference("commands/gsd/autonomous.md");
    assert!(
        command
            .contains("Pauses only for user decisions (hard-to-reverse and preference grey areas"),
        "commands/gsd/autonomous.md no longer says when it pauses"
    );
}

const MODEL_PROFILES: &str = "gsd-core/references/model-profiles.md";

/// v1.23 #39 (upstream #6447): the advisor section of the model profiles reference matches its sources: the per-agent
/// advisor tracker was closed as not planned, so it is no longer named as pending, and the caveats are stated (every
/// call sends the full transcript, the advisor's read is uncached in Claude Code, its tokens are billed and reported
/// apart, and how to turn a saved advisor off).
#[test]
fn model_profiles_states_the_advisor_caveats() {
    let profiles = reference(MODEL_PROFILES);
    for pending in ["is tracked upstream", "until it lands"] {
        assert!(
            !profiles.contains(pending),
            "{MODEL_PROFILES} still names the closed advisor tracker as pending ({pending:?})"
        );
    }
    for said in [
        "closed as not planned",
        "### Cost, accounting and the off switch",
        "**Every advisor call sends the calling agent's full transcript**",
        "**The advisor's own read is uncached by default.**",
        "**Advisor tokens are billed at the advisor model's rates and reported separately.**",
        "run `/advisor off`",
        "`CLAUDE_CODE_DISABLE_ADVISOR_TOOL=1`",
    ] {
        assert!(
            profiles.contains(said),
            "{MODEL_PROFILES} does not say {said:?}"
        );
    }
}
