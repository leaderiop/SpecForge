//! What a verb leaves for the way back, as git 2.54 leaves it: `ORIG_HEAD`, and `HEAD`'s reflog, whose words
//! `git switch -` reads.

use specforge_git::testing::Repo;

use super::{committed, git};
use crate::support::TestProject;

/// `main` and `side` apart by a file each, `old` behind both: `HEAD` on `main`.
fn forked() -> (TestProject, Repo) {
    let (project, repo, first) = committed();
    repo.branch("old", &first).branch("side", &first);
    git(&project, &["switch", "side"]).exits(0);
    repo.write("side.txt", "s\n").commit_all("side");
    git(&project, &["switch", "main"]).exits(0);
    repo.write("main.txt", "m\n").commit_all("main");
    (project, repo)
}

type Before = fn(&TestProject, &Repo);

fn clean(_: &TestProject, _: &Repo) {}
fn dirty(_: &TestProject, repo: &Repo) {
    repo.write("a.txt", "mine\n");
}
fn behind(project: &TestProject, _: &Repo) {
    git(project, &["switch", "old"]).exits(0);
}
/// Stopped at a conflict on `side.txt`.
fn picking(project: &TestProject, repo: &Repo) {
    repo.write("side.txt", "clash\n").commit_all("clash");
    git(project, &["cherry-pick", "side"]);
}
fn picked(project: &TestProject, repo: &Repo) {
    picking(project, repo);
    repo.write("side.txt", "settled\n").stage(&["side.txt"]);
}

/// What the lines added to a reflog say, and whether each goes to another commit.
fn added(was: &str, is: &str) -> Vec<String> {
    let lines = is.strip_prefix(was).expect("a reflog only grows").lines();
    lines
        .map(|line| {
            let (ends, said) = line.split_once('\t').unwrap_or((line, ""));
            let moved = ends[..40] != ends[41..81];
            format!("{} {said}", if moved { "moves" } else { "stays" })
        })
        .collect()
}

fn log(repo: &Repo, name: &str) -> String {
    std::fs::read_to_string(repo.git_dir().join("logs").join(name)).unwrap_or_default()
}

#[test]
fn head_s_reflog_and_orig_head_are_git_s() {
    // before the verb, the verb, what `HEAD`'s reflog gets, and whether `ORIG_HEAD` is where `HEAD` was
    let rows: &[(Before, &[&str], &[&str], bool)] = &[
        (
            clean,
            &["switch", "-c", "new"],
            &["stays checkout: moving from main to new"],
            false,
        ),
        (
            clean,
            &["switch", "-c", "new", "--at", "side"],
            &["moves checkout: moving from main to new"],
            false,
        ),
        (
            clean,
            &["reset", "--soft", "HEAD~1"],
            &["moves reset: moving to HEAD~1"],
            true,
        ),
        (
            clean,
            &["reset", "--hard", "side"],
            &["moves reset: moving to side"],
            true,
        ),
        (
            dirty,
            &["reset", "HEAD"],
            &["stays reset: moving to HEAD"],
            true,
        ),
        (
            dirty,
            &["stash", "push"],
            &["stays reset: moving to HEAD"],
            true,
        ),
        (dirty, &["merge", "old"], &[], true),
        (clean, &["merge", "old"], &[], true),
        (
            behind,
            &["merge", "side"],
            &["moves merge side: Fast-forward"],
            true,
        ),
        (
            clean,
            &["merge", "side"],
            &["moves merge side: Merge made by specforge."],
            true,
        ),
        (
            clean,
            &["cherry-pick", "side"],
            &["moves cherry-pick: side"],
            false,
        ),
        (
            clean,
            &["revert", "HEAD"],
            &["moves revert: Revert \"main\""],
            false,
        ),
        (
            picked,
            &["commit", "-m", "x"],
            &["moves commit (cherry-pick): x"],
            false,
        ),
        (
            clean,
            &["commit", "--allow-empty", "-m", "x"],
            &["moves commit: x"],
            false,
        ),
    ];
    for (before, args, lines, orig) in rows {
        let (project, repo) = forked();
        before(&project, &repo);
        let at = repo.git_dir().join("ORIG_HEAD");
        let _ = std::fs::remove_file(&at);
        let (head, was) = (repo.sha("HEAD"), log(&repo, "HEAD"));
        git(&project, args).exits(0);
        assert_eq!(added(&was, &log(&repo, "HEAD")), *lines, "{args:?}");
        let left = std::fs::read_to_string(&at).ok();
        assert_eq!(left, orig.then(|| format!("{head}\n")), "{args:?}");
    }
}

/// A commit's hooks change nothing of what the reflog says of the verb.
#[cfg(unix)]
#[test]
fn a_merge_or_a_pick_with_hooks_is_named_as_one_without() {
    for (args, said) in [
        (
            ["merge", "side"],
            "moves merge side: Merge made by specforge.",
        ),
        (["cherry-pick", "side"], "moves cherry-pick: side"),
    ] {
        let (project, repo) = forked();
        super::hooks::hook(&repo, "commit-msg", "exit 0");
        super::hooks::hook(&repo, "prepare-commit-msg", "exit 0");
        let was = log(&repo, "HEAD");
        git(&project, &args).exits(0);
        assert_eq!(added(&was, &log(&repo, "HEAD")), [said], "{args:?}");
    }
}

/// git's abort is a reset to `HEAD`'s commit, by its id.
#[test]
fn an_abort_is_a_reset_in_the_reflog() {
    let (project, repo) = forked();
    picking(&project, &repo);
    let (head, was) = (repo.sha("HEAD"), log(&repo, "HEAD"));
    git(&project, &["cherry-pick", "--abort"]).exits(0);
    assert_eq!(
        added(&was, &log(&repo, "HEAD")),
        [format!("stays reset: moving to {head}")]
    );
    assert_eq!(repo.sha("ORIG_HEAD"), head);
}

#[test]
fn a_branch_s_reflog_names_its_start_as_the_person_did() {
    for (args, start) in [
        (&["branch", "create", "new"][..], "main"),
        (&["branch", "create", "new", "--at", "HEAD~1"], "HEAD~1"),
        (&["switch", "-c", "new"], "HEAD"),
        (&["switch", "-c", "new", "--at", "side"], "side"),
        (
            &["worktree", "add", "wt", "--branch", "new", "--create"],
            "HEAD",
        ),
    ] {
        let (project, repo) = forked();
        git(&project, args).exits(0);
        let said = added("", &log(&repo, "refs/heads/new"));
        assert_eq!(
            said,
            [format!("moves branch: Created from {start}")],
            "{args:?}"
        );
    }
}

#[test]
fn a_new_worktree_has_a_reflog() {
    let (project, repo) = forked();
    git(&project, &["worktree", "add", "wt", "--branch", "side"]).exits(0);
    let there = repo.git_dir().join("worktrees/wt");
    let said = added(
        "",
        &std::fs::read_to_string(there.join("logs/HEAD")).unwrap(),
    );
    assert_eq!(said, ["moves ", "stays reset: moving to HEAD"]);
    let orig = std::fs::read_to_string(there.join("ORIG_HEAD")).unwrap();
    assert_eq!(orig.trim(), repo.sha("side"));
}

/// As git: with `core.logAllRefUpdates` off no reflog is begun, and one that is there goes on.
#[test]
fn a_reflog_turned_off_is_not_begun() {
    let (project, repo) = forked();
    repo.config("[core]\n\tlogAllRefUpdates = false\n");
    git(&project, &["worktree", "add", "wt", "--branch", "side"]).exits(0);
    assert!(!repo.git_dir().join("worktrees/wt/logs/HEAD").exists());
    let was = log(&repo, "HEAD");
    git(&project, &["reset", "HEAD"]).exits(0);
    assert_eq!(
        added(&was, &log(&repo, "HEAD")),
        ["stays reset: moving to HEAD"]
    );
}
