//! One test per text re-port of gsd-core v1.24.0's adoption map, each named after what fails when the embedded text is
//! wrong. Each reads the text an agent reads: the asset as embedded, or the prompt as it renders on every host.

use gsd_core::prompts::render_text;
use prompt_combos::prompts;

#[path = "common/files.rs"]
mod files;
#[path = "common/prompt_combos.rs"]
mod prompt_combos;
#[path = "common/workflow_steps.rs"]
mod workflow_steps;

#[path = "ported_fixes/review.rs"]
mod review;
#[path = "ported_fixes/settings.rs"]
mod settings;

const HOSTS: [&str; 3] = ["claude-code", "codex", "cursor"];

/// The text of the prompt `command` (its stem, `new-project`) on every host, rendered with no argument.
fn rendered(command: &str) -> Vec<(&'static str, String)> {
    let (_, combos) = prompts()
        .into_iter()
        .find(|(stem, _)| stem == command)
        .unwrap_or_else(|| panic!("{command} is not a prompt"));
    let (arguments, values) = &combos[0];
    HOSTS
        .iter()
        .map(|host| {
            let text = render_text(command, host, arguments, values)
                .unwrap_or_else(|e| panic!("{command} on {host}: {e}"));
            (*host, text)
        })
        .collect()
}

/// v1.20.1 #104 / v1.21 #35 (upstream #5905): a new project or milestone is discussed before it is planned, so the
/// command's hand-off names `discuss-phase` as the next step, and `plan-phase` never "starts execution".
#[test]
fn the_new_project_and_milestone_hand_off_to_discuss_phase() {
    for command in ["new-project", "new-milestone"] {
        for (host, text) in rendered(command) {
            let after = text
                .lines()
                .find(|l| l.starts_with("**After"))
                .unwrap_or_else(|| panic!("{command} on {host}: no `**After` hand-off line"));
            assert!(
                after.contains("gsd-discuss-phase") && after.contains("gsd-execute-phase"),
                "{command} on {host}: the hand-off does not name discuss-phase, then execute-phase: {after}"
            );
            assert!(
                !text.contains("to start execution"),
                "{command} on {host}: says plan-phase starts execution: {after}"
            );
        }
    }
}

/// v1.23 #28 (upstream #5416): `git reset --hard` destroys work, so the executor grants itself no exception to its ban
/// and git-integration never offers it as the way back to a good task. Every line of either text that names it says it
/// has no exception.
#[test]
fn no_agent_or_reference_grants_a_hard_reset() {
    for path in [
        "agents/gsd-executor.md",
        "gsd-core/references/git-integration.md",
    ] {
        // an agent body is embedded by the agent roster, not the prompt assets: read the file both come from
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(path);
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{path}: {e}"));
        for (n, line) in text.lines().enumerate() {
            if line.contains("git reset --hard") {
                assert!(
                    line.contains("no exception"),
                    "{path}:{}: grants or offers a hard reset: {line}",
                    n + 1
                );
            }
        }
    }
}

/// The text of the prompt `command` on `host`, rendered with the typed arguments `given` (`(name, value)`) and no other.
fn rendered_with(command: &str, host: &str, given: &[(&str, &str)]) -> String {
    let declaration = gsd_core::build().declaration();
    let prompt = declaration
        .surfaces
        .prompts
        .iter()
        .find(|p| p.id.replace('_', "-") == command)
        .unwrap_or_else(|| panic!("{command} is not a prompt"));
    let values: gsd_kit::prompt::args::Values = prompt
        .args
        .iter()
        .map(|a| {
            let value = given.iter().find(|(n, _)| *n == a.name);
            (a.name.clone(), value.map(|(_, v)| v.to_string()))
        })
        .collect();
    let arguments: Vec<String> = given
        .iter()
        .map(|(n, v)| format!("--{} {v}", n.replace('_', "-")))
        .collect();
    render_text(command, host, &arguments.join(" "), &values)
        .unwrap_or_else(|e| panic!("{command} on {host}: {e}"))
}

/// v1.23 #40 (upstream #6490): `gh pr create --base` takes a bare branch, so for a target given as `origin/main` the
/// hint passes `main`. The bare branch is `specforge git rev`'s `remote_branch`, read once into `PR_BASE` (the target
/// itself when it names no remote); git keeps the full ref in `$TARGET`. `cli::prompts_git` runs the lines.
#[test]
fn the_pr_branch_hint_takes_the_bare_branch() {
    for host in HOSTS {
        let text = rendered_with("pr-branch", host, &[("target", "origin/main")]);
        assert!(
            text.contains(r#"TARGET="origin/main""#),
            "{host}: the typed target does not reach TARGET"
        );
        assert!(
            text.contains(
                r#"PR_BASE=$(specforge git rev "$TARGET" --pick '.revs[0].remote_branch'); [ -n "$PR_BASE" ] || PR_BASE=$TARGET"#
            ),
            "{host}: PR_BASE is not the bare branch of the target"
        );
        let hints: Vec<&str> = text
            .lines()
            .filter(|l| l.trim_start().starts_with("gh pr create"))
            .collect();
        assert!(!hints.is_empty(), "{host}: no gh pr create hint");
        for hint in hints {
            assert!(
                hint.contains("--base '{PR_BASE}'"),
                "{host}: the hint does not pass the bare branch: {hint}"
            );
        }
    }
}

/// What gsd-core v1.24.0 added to the phase run and `@gsd/core` refuses (`[no-tdd-deviations]`, ACCEPTANCE.md): the
/// TDD deviations file, and the force-MVP-gate flag that takes a reason and writes it. A blocking TDD gate here would
/// record a `deviation` entity. The forms v1.24.0 dropped for that flag (offering it bare to ship anyway, as an
/// escape hatch not yet built) go too; `execute-mvp-tdd.md` still words its own, which its re-port removes.
const TDD_DEVIATIONS: [&str; 5] = [
    "TDD-DEVIATIONS",
    "--force-mvp-gate \"",
    "FORCE_MVP_GATE",
    "--force-mvp-gate to ship anyway",
    "not-yet-implemented escape hatch",
];

/// The lines of `text` that write the deviations file or take the force-MVP-gate flag, as `{path}:{n}: {line}`.
fn tdd_deviations(path: &str, text: &str) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| TDD_DEVIATIONS.iter().any(|p| l.contains(p)))
        .map(|(n, l)| format!("{path}:{}: {}", n + 1, l.trim()))
        .collect()
}

/// No embedded asset of `@gsd/core` or `@gsd/security` tells an agent to write a TDD deviations file or to pass the
/// force-MVP-gate flag. The check first catches v1.24.0's own line planted in a copy of execute-phase.md.
#[test]
fn no_asset_writes_tdd_deviations() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let command = "commands/gsd/execute-phase.md";
    let theirs = std::fs::read_to_string(
        std::path::Path::new(gsd_kit::snapshot!("commands/gsd")).join("execute-phase.md"),
    )
    .expect("v1.24.0's execute-phase.md");
    let planted = theirs
        .lines()
        .find(|l| l.contains("TDD-DEVIATIONS.md"))
        .expect("v1.24.0 names the deviations file");
    let ours = std::fs::read_to_string(root.join("assets").join(command)).expect("ours");
    let caught = tdd_deviations(command, &format!("{ours}\n{planted}\n"));
    assert!(
        caught.iter().any(|hit| hit.ends_with(planted.trim())),
        "the check misses v1.24.0's line: {caught:?}"
    );
    let mut hits = Vec::new();
    for dir in ["assets", "../security/assets"] {
        let base = root.join(dir);
        for path in files::under(&base) {
            if path.extension().is_some_and(|e| e == "md") {
                let rel = path.strip_prefix(&base).expect("under the base");
                let text = std::fs::read_to_string(&path).expect("an asset");
                hits.extend(tdd_deviations(&rel.to_string_lossy(), &text));
            }
        }
    }
    assert!(hits.is_empty(), "TDD deviations:\n{}", hits.join("\n"));
}

/// The body `agent` (its id, `gsd-planner`) installs with, as Claude Code reads it: the ported body, then SpecForge's
/// own sections, each reference re-pointed at the command that serves it.
fn installed(agent: &str) -> String {
    let found = gsd_core::agents::roster::AGENTS
        .iter()
        .find(|a| a.id == agent)
        .unwrap_or_else(|| panic!("{agent} is not an agent"));
    gsd_core::agents::repointed(&format!(
        "{}{}",
        found.full,
        gsd_core::agents::after_body(agent)
    ))
}

/// The embedded references a re-pointed `text` names (`specforge gsd reference <path>`), each with its text.
fn named_references(text: &str) -> Vec<(String, &'static str)> {
    let mut named: Vec<(String, &'static str)> = Vec::new();
    for (at, _) in text.match_indices("specforge gsd reference ") {
        let path: String = text[at + "specforge gsd reference ".len()..]
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '`')
            .collect();
        if named.iter().all(|(p, _)| *p != path) {
            let body = gsd_core::prompts::asset(&path)
                .unwrap_or_else(|| panic!("names {path}, which is not embedded"));
            named.push((path, body));
        }
    }
    named
}

const VERIFY_VALIDATION: &str = "gsd-core/references/planner-verify-command-validation.md";

/// v1.23 #7 (upstream #6484): the planner checks each automated verify command without running it, by the rules of
/// `planner-verify-command-validation.md`, so the reference is embedded and the installed planner names it.
#[test]
fn the_planner_embeds_its_verify_command_validation_reference() {
    assert!(
        gsd_core::prompts::asset(VERIFY_VALIDATION).is_some(),
        "{VERIFY_VALIDATION} is not embedded"
    );
    let planner = installed("gsd-planner");
    assert!(
        named_references(&planner)
            .iter()
            .any(|(path, _)| path == VERIFY_VALIDATION),
        "the planner does not name {VERIFY_VALIDATION}"
    );
}

/// v1.24 #63: the planner is shown the rules gsd-core's `verify.plan-structure` applies before it writes, under the
/// codes `specforge check` reports them by: B1 is `gsd/E325`, B2 `gsd/W326` (ADR 0394 D15). A plan's `executor_runtime`
/// is informational here (`[executor-runtime-informational]`), so neither the planner nor a reference it names says a
/// value of it is refused.
#[test]
fn the_planner_reference_names_the_plan_structure_codes() {
    let planner = installed("gsd-planner");
    for code in [
        "gsd/E303", "gsd/W304", "gsd/E314", "gsd/E320", "gsd/W324", "gsd/E322", "gsd/E325",
        "gsd/W326", "gsd/E507",
    ] {
        assert!(planner.contains(code), "the planner does not name {code}");
    }
    let refused = |l: &str| {
        let l = l.to_lowercase();
        l.contains("executor_runtime")
            && ["refus", "cannot", "must be", "reject", "not allowed"]
                .iter()
                .any(|w| l.contains(w))
    };
    let mut texts = vec![("agents/gsd-planner.md".to_string(), planner.as_str())];
    let named = named_references(&planner);
    texts.extend(named.iter().map(|(p, t)| (p.clone(), *t)));
    for (path, text) in texts {
        for (n, line) in text.lines().enumerate() {
            assert!(
                !refused(line),
                "{path}:{}: says an executor_runtime value is refused: {line}",
                n + 1
            );
        }
    }
}

/// v1.21 #41 (upstream #5928): the verifier harvests every `<human-check>` block a plan deferred to the end of the
/// phase, a pre-verified one too: a verdict already recorded in its `<expected>` is no reason to drop it from the human
/// verification list, and `<expected>` reaches the list unmodified. It is deduplicated only against the verifier's own
/// analysis.
#[test]
fn the_verifier_harvests_pre_verified_human_checks() {
    let verifier = installed("gsd-verifier");
    let merge = verifier
        .lines()
        .find(|l| l.starts_with("Merge those harvested items"))
        .expect("the verifier's harvest merge line");
    for said in [
        "Harvest every block, even one whose `<expected>` already records a verdict",
        "a recorded verdict is not a reason to omit the check",
        "`<expected>` is carried through unmodified",
        "Deduplicate only against your own analysis",
    ] {
        assert!(
            merge.contains(said),
            "the merge line does not say {said:?}: {merge}"
        );
    }
}

/// The agents whose bodies name project skills, each `<id>` or `<id>.compact`: v1.24 #14 re-ported them to read a
/// skill's frontmatter first.
const READS_SKILLS: [&str; 13] = [
    "gsd-executor",
    "gsd-planner",
    "gsd-verifier",
    "gsd-phase-researcher",
    "gsd-plan-checker",
    "gsd-integration-checker",
    "gsd-integration-checker.compact",
    "gsd-nyquist-auditor",
    "gsd-nyquist-auditor.compact",
    "gsd-roadmapper",
    "gsd-roadmapper.compact",
    "gsd-pattern-mapper",
    "gsd-pattern-mapper.compact",
];

/// Every agent body `@gsd/core` installs, `(<id> or <id>.compact, re-pointed text)`.
fn agent_bodies() -> Vec<(String, String)> {
    let mut bodies = Vec::new();
    for agent in gsd_core::agents::roster::AGENTS.iter() {
        let after = gsd_core::agents::after_body(agent.id);
        bodies.push((
            agent.id.to_string(),
            gsd_core::agents::repointed(&format!("{}{after}", agent.full)),
        ));
        if let Some(compact) = agent.compact {
            bodies.push((
                format!("{}.compact", agent.id),
                gsd_core::agents::repointed(&format!("{compact}{after}")),
            ));
        }
    }
    bodies
}

/// v1.24 #14: an agent reads each project skill's frontmatter (`name`, `description`) first and its whole `SKILL.md`
/// only when the description fits the task. The rule is the skills discovery reference the agent's `Project skills`
/// line names, read with the agent; no body tells it to read every `SKILL.md` whole. The list is every installed body
/// that names project skills.
#[test]
fn every_agent_reads_a_skill_frontmatter_first() {
    let whole = |l: &str| {
        let l = l.to_lowercase();
        l.contains("read `skill.md` for each")
            || l.contains("read `skill.md` per skill")
            || l.contains("read each `skill.md`")
            || l.contains("read `skill.md` for each skill")
    };
    let bodies = agent_bodies();
    for name in READS_SKILLS {
        let (_, body) = bodies
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("{name} is not an installed body"));
        let line = body
            .lines()
            .find(|l| l.starts_with("**Project skills:**"))
            .unwrap_or_else(|| panic!("{name}: no `**Project skills:**` line"));
        let rules = named_references(line);
        assert!(
            !rules.is_empty(),
            "{name}: its project skills line names no reference: {line}"
        );
        for (path, text) in rules {
            assert!(
                text.contains("frontmatter")
                    && text.contains("only when its `description` fits the task"),
                "{name}: {path} does not say frontmatter first, the body only when it applies"
            );
            assert!(
                !text.lines().any(whole),
                "{name}: {path} reads every SKILL.md whole"
            );
        }
        for (n, l) in body.lines().enumerate() {
            assert!(
                !whole(l),
                "{name}:{}: reads every SKILL.md whole: {l}",
                n + 1
            );
        }
    }
    let naming: Vec<&str> = bodies
        .iter()
        .filter(|(_, body)| body.to_lowercase().contains("project skills"))
        .map(|(n, _)| n.as_str())
        .collect();
    let mut listed = READS_SKILLS.to_vec();
    listed.sort_unstable();
    let mut naming = naming;
    naming.sort_unstable();
    assert_eq!(
        listed, naming,
        "the list is not every body that names project skills"
    );
}

const COMPACT_SUMMARY: &str = "gsd-core/templates/summary.compact.md";

/// v1.24.0 ships `templates/summary.compact.md`, the compact SUMMARY template execute-plan's `create_summary` step
/// names beside the full one. It is embedded, and the rendered execute-plan reads it through the command that serves
/// it, on every host.
#[test]
fn execute_plan_names_the_compact_summary_template() {
    assert!(
        gsd_core::prompts::asset(COMPACT_SUMMARY).is_some(),
        "{COMPACT_SUMMARY} is not embedded"
    );
    let served = format!("specforge gsd reference {COMPACT_SUMMARY}");
    for (host, text) in rendered("execute-plan") {
        let step = text
            .split("<step name=\"create_summary\">")
            .nth(1)
            .and_then(|s| s.split("</step>").next())
            .unwrap_or_else(|| panic!("execute-plan on {host}: no create_summary step"));
        assert!(
            step.contains(&served),
            "execute-plan on {host}: create_summary does not read {COMPACT_SUMMARY}"
        );
    }
}

/// The prompts whose executor, planner or researcher spawn is held to read project skills by description; each later
/// re-port of a spawning workflow adds its prompt.
const SPAWNS_READ_SKILLS: &[&str] = &["execute-phase", "plan-phase"];

/// v1.24 #17: a spawned agent reads each project skill's `SKILL.md` frontmatter, and the whole file only when its
/// description fits; the spawn prompt never asks it to read every `SKILL.md` whole.
#[test]
fn a_spawn_prompt_reads_skills_by_description() {
    for command in SPAWNS_READ_SKILLS {
        for (host, text) in rendered(command) {
            let lines: Vec<&str> = text
                .lines()
                .filter(|l| {
                    let lower = l.to_lowercase();
                    lower.contains("project skills")
                        && (lower.contains("skill.md") || lower.contains("frontmatter"))
                })
                .collect();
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
}

/// The workflows whose verifier spawn is held to carry the `into: verifier` contributions; each later re-port of a
/// workflow that spawns the verifier adds it.
const HANDS_THE_VERIFIER_ITS_RULES: &[&str] = &["gsd-core/workflows/execute-phase.md"];

/// v1.23 #62 (upstream #6349, #5984): an active `contribution` hook with `into: verifier` at `execute:post` reaches
/// the verifier. The step that spawns `gsd-verifier` asks the capability extensions for the `execute:post` hooks,
/// selects the verifier's contributions, and its prompt carries them after the verifier's skills.
#[test]
fn into_verifier_contributions_reach_the_verifier() {
    const SPAWN: &str = "subagent_type=\"gsd-verifier\"";
    for path in HANDS_THE_VERIFIER_ITS_RULES {
        let texts = workflow_steps::with_steps(path);
        let (step, text) = texts
            .iter()
            .find(|(_, text)| text.contains(SPAWN))
            .unwrap_or_else(|| {
                panic!("{path}: neither it nor a step it names spawns gsd-verifier")
            });
        assert!(
            text.contains("specforge gsd \"$c-hooks\" execute:post "),
            "{step}: does not ask the capability extensions for the execute:post hooks"
        );
        assert!(
            text.contains("`into == \"verifier\"`"),
            "{step}: does not select the `into: verifier` contributions"
        );
        let skills = text
            .find("${VERIFIER_SKILLS}")
            .unwrap_or_else(|| panic!("{step}: the verifier's prompt carries no skills"));
        let prompt = &text[skills..];
        let end = prompt.find(SPAWN).expect("the spawn follows its prompt");
        assert!(
            prompt[..end].contains("${VERIFIER_CONTRIBUTIONS}"),
            "{step}: the verifier's prompt does not carry its contributions after its skills"
        );
    }
}

/// The step plan-phase reads to dispatch the `plan:pre` steps and gates its dedicated sections do not own.
const PLAN_PRE_DISPATCH: &str = "gsd-core/workflows/plan-phase/steps/plan-pre-dispatch.md";

/// The text of plan-phase's section `## <heading>` up to the next `## <number>.` heading.
fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text
        .find(&format!("\n## {heading}"))
        .unwrap_or_else(|| panic!("no section {heading}"));
    let rest = &text[start + 1..];
    let end = rest[3..].find("\n## ").map_or(rest.len(), |at| at + 3);
    &rest[..end]
}

/// v1.21 #42 (upstream #5982, #5983): plan-phase dispatches every active `plan:pre` command step, skill step and gate
/// through `plan-pre-dispatch.md`, in manual and auto-chain mode alike, and the research-exists path goes on through
/// the validation strategy (5.5), the security gate (5.55), the UI gate (5.6) and the codebase-drift check (5.65)
/// instead of skipping to step 6.
#[test]
fn plan_phase_dispatches_every_plan_pre_contribution() {
    let texts = workflow_steps::with_steps("gsd-core/workflows/plan-phase.md");
    let (_, step) = texts
        .iter()
        .find(|(path, _)| path == PLAN_PRE_DISPATCH)
        .unwrap_or_else(|| panic!("plan-phase does not name {PLAN_PRE_DISPATCH}"));
    for (what, needle) in [
        ("a skill step", "`ref.skill`"),
        ("an agent step", "`ref.agent`"),
        ("a command step", "`ref.command`"),
        ("a named-query gate", "`check.query`"),
        ("a predicate gate", "`check.predicate`"),
        ("both modes", "manual and auto-chain mode alike"),
        ("the blocking exit", "Do not spawn the planner"),
    ] {
        assert!(
            step.contains(needle),
            "{PLAN_PRE_DISPATCH}: dispatches no {what} ({needle})"
        );
    }
    let to_step_six =
        regex::Regex::new(r"(?i)\b(skip|continue|go on|proceed)\w*( silently)? to step 6\b")
            .expect("a regex");
    for (host, text) in rendered("plan-phase") {
        let research = section(&text, "5. Handle Research");
        let exists = research
            .lines()
            .find(|l| l.starts_with("**If `has_research` is true"))
            .unwrap_or_else(|| panic!("plan-phase on {host}: no research-exists path"));
        assert!(
            exists.contains("continue to step 5.5"),
            "plan-phase on {host}: the research-exists path skips the gates: {exists}"
        );
        for heading in ["5. Handle Research", "5.5. ", "5.55. ", "5.6. "] {
            let skips: Vec<&str> = section(&text, heading)
                .lines()
                .filter(|l| {
                    to_step_six.is_match(l)
                        && !l.starts_with("**Branch 1")
                        && !l.contains("do not proceed")
                })
                .collect();
            assert!(
                skips.is_empty(),
                "plan-phase on {host}: §{heading} skips past the gates after it: {skips:?}"
            );
        }
        assert!(
            text.contains(&format!("read and execute `{PLAN_PRE_DISPATCH}`")),
            "plan-phase on {host}: §5.6 does not run the generic dispatch"
        );
    }
}

/// What gsd-core v1.24.0 added to the planner wait and `@gsd/core` refuses (`[no-return-receipts]`, ACCEPTANCE.md):
/// a return receipt file each spawn writes under the phase directory. Here the watch ends on the agent's own return or
/// reads the graph, so no asset names the receipt directory, the receipt line or its helpers.
const RETURN_RECEIPTS: [&str; 6] = [
    ".gsd-returns",
    "<return_receipt>",
    "{receipt}",
    "gsd_receipt_path",
    "gsd_return_body",
    "gsd_return_marker",
];

/// The lines of `text` that name a return receipt, as `{path}:{n}: {line}`.
fn return_receipts(path: &str, text: &str) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| RETURN_RECEIPTS.iter().any(|p| l.contains(p)))
        .map(|(n, l)| format!("{path}:{}: {}", n + 1, l.trim()))
        .collect()
}

/// No embedded asset of `@gsd/core` or `@gsd/security` tells an agent to write a return receipt or the orchestrator
/// to read one. The check first catches v1.24.0's own line planted in a copy of stall-detection-helpers.md.
#[test]
fn no_asset_writes_return_receipts() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let helpers = "gsd-core/workflows/plan-phase/steps/stall-detection-helpers.md";
    let theirs = std::fs::read_to_string(
        std::path::Path::new(gsd_kit::snapshot!("gsd-core/workflows/plan-phase/steps"))
            .join("stall-detection-helpers.md"),
    )
    .expect("v1.24.0's stall-detection-helpers.md");
    let planted = theirs
        .lines()
        .find(|l| l.contains(".gsd-returns/"))
        .expect("v1.24.0 names the receipt directory");
    let ours = std::fs::read_to_string(root.join("assets").join(helpers)).expect("ours");
    let caught = return_receipts(helpers, &format!("{ours}\n{planted}\n"));
    assert!(
        caught.iter().any(|hit| hit.ends_with(planted.trim())),
        "the check misses v1.24.0's line: {caught:?}"
    );
    let mut hits = Vec::new();
    for dir in ["assets", "../security/assets"] {
        let base = root.join(dir);
        for path in files::under(&base) {
            if path.extension().is_some_and(|e| e == "md") {
                let rel = path.strip_prefix(&base).expect("under the base");
                let text = std::fs::read_to_string(&path).expect("an asset");
                hits.extend(return_receipts(&rel.to_string_lossy(), &text));
            }
        }
    }
    assert!(hits.is_empty(), "return receipts:\n{}", hits.join("\n"));
}

/// v1.23 #4 (upstream #6493, #4617): an unattended plan-review convergence run. With `--on-escalation exit` the loop
/// asks nothing and ends on a `CONVERGENCE_STATUS` line with one of its four values; the review agent is passed
/// `--cycle-summary`, and the `CYCLE_SUMMARY` counters the loop prints are the open HIGH and actionable concerns of
/// the round the review recorded, read with `specforge query` (no computed status is read).
#[test]
fn plan_review_convergence_reports_its_status() {
    for host in HOSTS {
        let text = rendered_with(
            "plan-review-convergence",
            host,
            &[("phase", "3"), ("on_escalation", "exit")],
        );
        assert!(
            text.contains(r#"ON_ESCALATION="exit""#),
            "{host}: the typed --on-escalation does not reach ON_ESCALATION"
        );
        // `converged` is its own line; the other three are the rows of the table the final line's `{status}` takes
        assert!(
            text.contains("CONVERGENCE_STATUS: converged cycles={cycle}")
                && text.contains("CONVERGENCE_STATUS: {status} cycles={cycle}"),
            "{host}: no CONVERGENCE_STATUS line"
        );
        for status in ["open_conflicts", "stalled", "max_cycles"] {
            assert!(
                text.lines()
                    .any(|l| l.starts_with('|')
                        && l.trim_end().ends_with(&format!("| `{status}` |"))),
                "{host}: CONVERGENCE_STATUS never reads {status}"
            );
        }
        assert!(
            text.contains("--cycle-summary"),
            "{host}: the review agent is not passed --cycle-summary"
        );
        let summary =
            "CYCLE_SUMMARY: current_high={HIGH_COUNT} current_actionable={ACTIONABLE_COUNT}";
        assert!(
            text.contains(summary),
            "{host}: the loop prints no cycle counters ({summary})"
        );
        for (count, field) in [
            ("HIGH_COUNT", "open.high"),
            ("ACTIONABLE_COUNT", "open.actionable"),
        ] {
            assert!(
                text.lines().any(|l| l
                    .starts_with(&format!("{count}=$(specforge query \"$REVIEW_ID\""))
                    && l.contains(field)),
                "{host}: {count} is not read from the review round's {field}"
            );
        }
        assert!(
            !text.contains("convergence_status"),
            "{host}: reads a computed convergence status"
        );
        let ask = rendered_with("plan-review-convergence", host, &[("phase", "3")]);
        assert!(
            ask.contains(r#"ON_ESCALATION="ask""#),
            "{host}: --on-escalation does not default to ask"
        );
    }
}
