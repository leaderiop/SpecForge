//! Ported from gsd-core v1.24.0 tests/worktree-safety.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The text cases of the block `bug #3384: adjacent worktree data-loss guards`. Upstream reads its own agent,
//! reference and workflow texts; these cases read the ones `@gsd/core` ships. The other cases of the block test
//! gsd-tools' worktree CLI and health rules and are skipped with their reasons.

use regex::Regex;

/// One line naming a hard reset: a word starting "hard" and a word starting "reset", in either order (upstream's
/// `HARD_RESET_SPELLING`; the first two alternatives also cross a line break between non-word characters).
const HARD_RESET_SPELLING: &str =
    r"(?i)\bhard\W*reset|\breset\W+hard|\bhard.*\breset|\breset.*\bhard";

/// `git … reset` or `reset … git`, in either order on one line; the `\s` before "reset" may be a line feed (upstream's
/// `GIT_RESET_ANY_FORM`).
const GIT_RESET_ANY_FORM: &str = r"(?i)git\b.*\sreset|\breset\b.*\bgit\b";

fn asset(path: &str) -> String {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(path);
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Why `remove-workspace.md` would not fail closed when a worktree removal fails, if it would not (upstream's
/// `remove-workspace fails closed`): the failure flag is set once before the per-repo loop, the removal stays inside
/// the loop and nothing swallows its failure, and the text refuses to delete the workspace.
fn fails_closed(text: &str) -> Result<(), &'static str> {
    let removal = r#"specforge git worktree remove "$WORKSPACE_PATH/$REPO_NAME""#;
    let (Some(init), Some(each), Some(remove)) = (
        text.find("REMOVE_FAILED=false"),
        text.find("For each of them:"),
        text.find(removal),
    ) else {
        return Err("the flag, the per-repo loop or the removal is missing");
    };
    let swallowed = Regex::new(r#"worktree remove "\$WORKSPACE_PATH/\$REPO_NAME".*\|\| true"#)
        .expect("a regex");
    if !(init < each && each < remove) {
        Err("the flag is set once, before the per-repo loop, and the removal is inside it")
    } else if swallowed.is_match(text) {
        Err("a failed removal is swallowed")
    } else if !text.contains(r#"Refusing to delete "$WORKSPACE_PATH""#) {
        Err("nothing refuses to delete the workspace")
    } else {
        Ok(())
    }
}

/// The text outside fenced code blocks (upstream's `stripFencedCode(…).text`).
fn unfenced(text: &str) -> Vec<&str> {
    let mut fence: Option<&str> = None;
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim_start();
        let opener = ["```", "~~~"].into_iter().find(|f| t.starts_with(f));
        match (fence, opener) {
            (None, Some(f)) => fence = Some(f),
            (Some(open), Some(f)) if f == open => fence = None,
            (None, None) => out.push(line),
            _ => {}
        }
    }
    out
}

/// The cases of the block this module runs, each asserted where it is written.
pub(super) fn data_loss_ported(port: &mut impl FnMut(&str)) {
    let hard = Regex::new(HARD_RESET_SPELLING).expect("the pattern compiles");
    let any = Regex::new(GIT_RESET_ANY_FORM).expect("the pattern compiles");

    // the fragment the worktree agents embed: diagnose-issues names it rather than inlining a copy; it asks the branch
    // check before the agent namespace, never rewrites the worktree and fails closed with exit 42
    assert!(asset("gsd-core/workflows/diagnose-issues.md").contains("worktree-branch-check.md"));
    let fragment = asset("gsd-core/references/worktree-branch-check.md");
    let branch = fragment
        .find("specforge gsd branch-check --pick . --fields branch,detached,protected")
        .expect("the fragment asks the branch check first");
    let namespace = fragment
        .find("specforge gsd branch-check --pick .agent")
        .expect("the fragment requires the agent namespace");
    assert!(branch > 0 && namespace > branch);
    assert!(!fragment.contains("git reset --hard {EXPECTED_BASE}"));
    assert!(fragment.contains("exit 42"));
    port(
        "diagnose-issues references canonical fragment; fragment is verify-only and fails closed (#48)",
    );

    for (text, matches) in [
        ("hardreset", true),
        ("Use hardReset() at startup", true),
        ("reset\n--hard", true),
        ("reset\nhard", true),
        ("git reset -q --hard", true),
        ("a `--hard` reset is allowed at startup", true),
        ("- Can `git reset\n  --hard` to last successful task", true),
        ("`git reset` with `--hard`", true),
        ("a hard-reset", true),
        ("a hard git reset is fine", true),
        ("reset hard to the last task", true),
        ("Hard-resetting the worktree is allowed", true),
        ("the executor hard-resets the branch", true),
        ("hard\nreset", true),
        ("git reset\n--hard", true),
        ("git reset\r\n--hard", true),
        ("reset the counter\nhard cap", false),
        ("git reset --soft HEAD~1", false),
        ("the fix-attempt limit is a hard cap", false),
    ] {
        assert_eq!(hard.is_match(text), matches, "{text:?}");
    }
    port(
        "HARD_RESET_SPELLING ${matches ? 'matches' : 'does not match'} ${JSON.stringify(text)} (#5310)",
    );

    // the executor's prohibited list names `git reset --hard` in one bullet, bare or with its note, as list text, and
    // no other line of the agent names a hard reset
    let executor = asset("agents/gsd-executor.md");
    let lines: Vec<&str> = executor.lines().collect();
    let heading = lines
        .iter()
        .position(|l| *l == "**Prohibited commands in worktree context:**")
        .expect("gsd-executor.md keeps its prohibited list");
    let mut bullets: Vec<String> = Vec::new();
    let mut after_blank = false;
    for line in &lines[heading + 1..] {
        let blank = line.trim().is_empty();
        if line.starts_with("- ") {
            bullets.push((*line).to_string());
        } else if !blank && !bullets.is_empty() && line.starts_with([' ', '\t']) {
            let last = bullets.last_mut().expect("a bullet");
            last.push('\n');
            last.push_str(line);
        } else if !blank {
            if !after_blank && let Some(last) = bullets.last_mut() {
                last.push('\n');
                last.push_str(line);
            }
            break;
        }
        after_blank = blank;
    }
    let reset: Vec<&String> = bullets
        .iter()
        .filter(|b| b.contains("`git reset --hard`"))
        .collect();
    assert_eq!(reset.len(), 1, "{bullets:#?}");
    let bullet = Regex::new(
        r"^- `git reset --hard`(?: \(no exception: `<worktree_branch_check>` is verify-only, #48\))?$",
    )
    .expect("the pattern compiles");
    assert!(bullet.is_match(reset[0]), "{}", reset[0]);
    assert!(unfenced(&executor).contains(&reset[0].as_str()));
    let naming: Vec<&str> = lines.iter().copied().filter(|l| hard.is_match(l)).collect();
    assert_eq!(naming, [reset[0].as_str()]);
    port("executor prohibits `git reset --hard` with no exception (#5310)");

    for (text, matches) in [
        ("git reset --hard {EXPECTED_BASE}", true),
        ("git -C \"$WT\" reset --soft HEAD", true),
        ("reset the branch with git", true),
        ("git -C \"$WT\"\nreset --hard", true),
        ("git fetch origin\nthen reset the counter", false),
        ("git status --porcelain", false),
    ] {
        assert_eq!(any.is_match(text), matches, "{text:?}");
    }
    port(
        "GIT_RESET_ANY_FORM ${matches ? 'matches' : 'does not match'} ${JSON.stringify(text)} (#5310)",
    );

    assert!(fragment.contains("VERIFY-ONLY"));
    assert!(!any.is_match(&fragment), "the fragment names a git reset");
    port("the branch check the old exemption named stays verify-only, with no reset (#48, #5310)");

    assert!(
        asset("gsd-core/workflows/execute-plan.md")
            .contains("@~/.claude/gsd-core/references/git-integration.md")
    );
    let git_integration = asset("gsd-core/references/git-integration.md");
    assert!(
        !hard.is_match(&git_integration),
        "git-integration.md offers a hard reset"
    );
    port(
        "git-integration.md, required reading for the executor, offers no hard reset as recovery (#48, #5310)",
    );

    let workspace = asset("gsd-core/workflows/remove-workspace.md");
    assert_eq!(fails_closed(&workspace), Ok(()));
    // the controls: a swallowed removal, and the flag reset inside the loop, are each caught
    let swallowed = workspace.replacen(
        r#"if ! specforge git worktree remove "$WORKSPACE_PATH/$REPO_NAME" 2>&1; then"#,
        r#"specforge git worktree remove "$WORKSPACE_PATH/$REPO_NAME" 2>&1 || true; if false; then"#,
        1,
    );
    assert_eq!(
        fails_closed(&swallowed),
        Err("a failed removal is swallowed")
    );
    let inside = workspace
        .replacen("REMOVE_FAILED=false\n", "\n", 1)
        .replacen(
            "SOURCE_REPO_PATH=",
            "REMOVE_FAILED=false\nSOURCE_REPO_PATH=",
            1,
        );
    assert!(fails_closed(&inside).is_err());
    port("remove-workspace fails closed when git worktree remove fails");
}
