//! One test per text re-port of gsd-core v1.24.0's adoption map, each named after what fails when the embedded text is
//! wrong. Each reads the text an agent reads: the asset as embedded, or the prompt as it renders on every host.

use gsd_core::prompts::render_text;
use prompt_combos::prompts;

#[path = "common/files.rs"]
mod files;
#[path = "common/prompt_combos.rs"]
mod prompt_combos;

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
/// record a `deviation` entity; the older lines that name `--force-mvp-gate` as an escape hatch not yet built stay.
const TDD_DEVIATIONS: [&str; 3] = ["TDD-DEVIATIONS", "--force-mvp-gate \"", "FORCE_MVP_GATE"];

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
