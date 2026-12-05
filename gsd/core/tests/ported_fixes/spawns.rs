//! What a spawned agent is handed: project skills read by description (v1.24 row 17) and the `into: verifier`
//! contributions (v1.23 row 62, upstream #6349). Each list is held equal to the workflows it stands for, read from
//! the embedded assets, so a workflow that starts to spawn one of these agents joins its list or fails here.

use super::{rendered, workflow_steps};

/// Every top-level embedded workflow (`gsd-core/workflows/<stem>.md`) with the step files it names, by path.
fn workflows() -> Vec<(&'static str, Vec<(String, String)>)> {
    gsd_core::prompts::asset_paths()
        .filter(|p| {
            p.strip_prefix("gsd-core/workflows/")
                .is_some_and(|name| !name.contains('/'))
        })
        .map(|p| (p, workflow_steps::with_steps(p)))
        .collect()
}

/// The stem of a workflow path: `gsd-core/workflows/quick.md` is `quick`, its prompt's stem.
fn stem(path: &str) -> &str {
    path.trim_start_matches("gsd-core/workflows/")
        .trim_end_matches(".md")
}

/// The lines of `text` that name project skills and how they are read.
fn skills_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| {
            let lower = l.to_lowercase();
            lower.contains("project skills")
                && (lower.contains("skill.md") || lower.contains("frontmatter"))
        })
        .collect()
}

/// The prompts whose executor, planner or researcher spawn is held to read project skills by description: every
/// workflow whose run names project skills (asserted below).
const SPAWNS_READ_SKILLS: &[&str] = &["execute-phase", "plan-phase", "quick"];

/// v1.24 #17: a spawned agent reads each project skill's `SKILL.md` frontmatter, and the whole file only when its
/// description fits; the spawn prompt never asks it to read every `SKILL.md` whole.
#[test]
fn a_spawn_prompt_reads_skills_by_description() {
    for command in SPAWNS_READ_SKILLS {
        for (host, text) in rendered(command) {
            let lines = skills_lines(&text);
            assert!(
                !lines.is_empty(),
                "{command} on {host}: its spawn prompt names no project skills"
            );
            for line in lines {
                let lower = line.to_lowercase();
                assert!(
                    !lower.contains("skill.md for each") && !lower.contains("read each skill.md"),
                    "{command} on {host}: reads every SKILL.md whole: {line}"
                );
                assert!(
                    lower.contains("frontmatter") && lower.contains("description fits"),
                    "{command} on {host}: does not read a skill by its description: {line}"
                );
            }
        }
    }
    let naming: Vec<&str> = workflows()
        .into_iter()
        .filter(|(_, texts)| texts.iter().any(|(_, text)| !skills_lines(text).is_empty()))
        .map(|(path, _)| stem(path))
        .collect();
    assert_eq!(
        naming, SPAWNS_READ_SKILLS,
        "SPAWNS_READ_SKILLS is not every workflow that names project skills"
    );
}

const SPAWN: &str = "subagent_type=\"gsd-verifier\"";
const RUNS_EXECUTE_PHASE: &str = "Skill(skill=\"gsd-execute-phase\"";

/// Whether a workflow's run asks the capability extensions for its `execute:post` hooks.
fn collects_execute_post(texts: &[(String, String)]) -> bool {
    texts
        .iter()
        .any(|(_, text)| text.contains("specforge gsd \"$c-hooks\" execute:post "))
}

/// The workflows whose run hands the `into: verifier` contributions to the verifier: each spawns `gsd-verifier`
/// itself, or collects `execute:post` hooks and runs execute-phase, whose verify step spawns it (asserted below).
const HANDS_THE_VERIFIER_ITS_RULES: &[&str] = &[
    "gsd-core/workflows/autonomous.md",
    "gsd-core/workflows/execute-phase.md",
    "gsd-core/workflows/quick-batch.md",
    "gsd-core/workflows/quick.md",
];

/// v1.23 #62 (upstream #6349, #5984): an active `contribution` hook with `into: verifier` at `execute:post` reaches
/// the verifier. The step that spawns `gsd-verifier` asks the capability extensions for the `execute:post` hooks,
/// selects the verifier's contributions, and its prompt carries them after the verifier's skills. A workflow that
/// collects `execute:post` hooks and runs execute-phase dispatches no contribution itself: it names execute-phase's
/// verify step as the one that hands them over.
#[test]
fn into_verifier_contributions_reach_the_verifier() {
    for path in HANDS_THE_VERIFIER_ITS_RULES {
        let texts = workflow_steps::with_steps(path);
        let Some((step, text)) = texts.iter().find(|(_, text)| text.contains(SPAWN)) else {
            let text = &texts[0].1;
            assert!(
                text.contains(RUNS_EXECUTE_PHASE)
                    && text.contains("`into: verifier`")
                    && text.contains("verify-phase-goal.md"),
                "{path}: spawns no gsd-verifier and does not name execute-phase's verify step as the one that hands \
                 the `into: verifier` contributions over"
            );
            continue;
        };
        assert!(
            text.contains("specforge gsd \"$c-hooks\" execute:post "),
            "{step}: does not ask the capability extensions for the execute:post hooks"
        );
        assert!(
            text.contains("`into == \"verifier\"`"),
            "{step}: does not select the `into: verifier` contributions"
        );
        let skills = ["${VERIFIER_SKILLS}", "${AGENT_SKILLS_VERIFIER}"]
            .iter()
            .find_map(|skills| text.find(skills))
            .unwrap_or_else(|| panic!("{step}: the verifier's prompt carries no skills"));
        let prompt = &text[skills..];
        let end = prompt.find(SPAWN).expect("the spawn follows its prompt");
        assert!(
            prompt[..end].contains("${VERIFIER_CONTRIBUTIONS}"),
            "{step}: the verifier's prompt does not carry its contributions after its skills"
        );
    }
    let handing: Vec<&str> = workflows()
        .into_iter()
        .filter(|(_, texts)| {
            texts.iter().any(|(_, text)| text.contains(SPAWN))
                || (collects_execute_post(texts) && texts[0].1.contains(RUNS_EXECUTE_PHASE))
        })
        .map(|(path, _)| path)
        .collect();
    assert_eq!(
        handing, HANDS_THE_VERIFIER_ITS_RULES,
        "HANDS_THE_VERIFIER_ITS_RULES is not every workflow that spawns the verifier or runs execute-phase after \
         collecting execute:post hooks"
    );
}
