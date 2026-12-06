//! The specforge-only scan reads every place a step can tell the agent to run a program, each with a planted control:
//! a shell block escaped in a dispatched prompt, a `text` or untagged fence, an indented code block and an inline run
//! the prose asks for; a fence the step displays to the person, and a run the prose forbids, are read as theirs.

use super::specforge_only::{self, Row};

fn lines(text: &str) -> Vec<String> {
    text.split('\n').map(String::from).collect()
}

fn tools(text: &str) -> Vec<String> {
    specforge_only::hits("a.md", &lines(text), &[])
        .into_iter()
        .map(|(_, tool, _): Row| tool)
        .collect()
}

/// The executor prompt `quick.md` dispatches holds an escaped shell block; its restore line, planted back as upstream
/// wrote it, is a hit, as it is in a plain untagged fence.
#[test]
fn a_shell_block_escaped_in_a_dispatched_prompt_is_read() {
    let quick = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/gsd-core/workflows/quick.md"
    ))
    .expect("quick.md");
    let ours = quick
        .lines()
        .find(|line| {
            line.trim_start()
                .starts_with("specforge git restore --source")
        })
        .expect("quick.md restores spec/ with specforge git restore");
    let planted = quick.replacen(
        ours,
        r#"  git restore --source="${QUICK_PLAN_COMMIT}" --worktree -- spec 2>/dev/null &&"#,
        1,
    );
    let hit = |text: &str| {
        specforge_only::hits("quick.md", &lines(text), &[])
            .into_iter()
            .any(|(_, tool, line)| tool == "git" && line.starts_with("git restore --source="))
    };
    assert!(!hit(&quick), "quick.md as shipped");
    assert!(hit(&planted), "the planted restore line");
    let prompt = "```\nTask(prompt=\"\n\\`\\`\\`bash\nSTAGED=\\$(git diff --cached --name-only)\n\\`\\`\\`\n\")\n```\n";
    assert_eq!(tools(prompt), ["git"]);
}

/// A `text` fence, an untagged one and an indented code block are read for programs run on their lines: a re-tag
/// does not hide `pytest`. A banner's words are no run.
#[test]
fn a_program_on_a_line_of_another_fence_or_indented_code_is_a_hit() {
    assert_eq!(
        tools("Then:\n\n```text\npytest    # Python\n```\n"),
        ["pytest"]
    );
    assert_eq!(tools("Then:\n\n```\nnpm run dev &\n```\n"), ["npm"]);
    assert_eq!(tools("Then:\n\n    go test ./...\n"), ["go"]);
    assert!(tools("Then:\n\n```text\nGSD ► PLANNING PHASE 3\nCommit it to git.\n```\n").is_empty());
}

/// A fence the step displays to the person holds the person's commands (ADR 0343 D9): read as theirs, not a hit.
#[test]
fn a_fence_the_step_displays_is_the_persons() {
    let shown = "Display results:\n```\nNext steps:\n  gh pr create --base main\n```\n";
    assert!(tools(shown).is_empty(), "{:?}", tools(shown));
    let ran = "Then:\n```\nNext steps:\n  gh pr create --base main\n```\n";
    assert_eq!(tools(ran), ["gh"]);
}

/// An inline run the prose tells the agent to run is a hit; one it forbids, or a bare tool name, is not.
#[test]
fn an_inline_run_the_prose_asks_for_is_a_hit() {
    for asked in [
        "1. Verify previous commits exist: `git log --oneline -5`",
        "If NO_GIT: Run `git init`.",
        "Capture `EXPECTED_BASE=$(git rev-parse HEAD)` before dispatch.",
        "Enable with: `gsd config-set workflow.x true`.",
    ] {
        assert_eq!(tools(asked).len(), 1, "{asked}");
    }
    for told in [
        "**NEVER run `git clean -fd` inside a worktree.**",
        "Commit it with `git` when done.",
        "The `git log --oneline` output lists the commits.",
        "**Bad:** `npm test 2>&1`",
    ] {
        assert!(tools(told).is_empty(), "{told}: {:?}", tools(told));
    }
    // a shell block's comment is prose: the program it asks for after a colon is a hit, one it names is not
    let comment = |text: &str| tools(&format!("```bash\n# {text}\nspecforge git head\n```\n"));
    assert_eq!(
        comment("Default-on; opt out with: gsd config-set workflow.x false"),
        ["gsd"]
    );
    assert!(comment("the commit git records: one per task").is_empty());
}
