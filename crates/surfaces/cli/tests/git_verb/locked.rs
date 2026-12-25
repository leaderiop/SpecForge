//! `specforge git`'s writes while another git holds the index (`.git/index.lock`): a verb git refuses then refuses before
//! it changes a file, a ref, a state file or the index, and one git allows does what git does (D-35(9)). Each row's
//! answer is what git 2.54 did on the same repository, but that git moves `ORIG_HEAD` before it refuses a merge.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use specforge_git::testing::Repo;

use super::{committed, git};
use crate::support::TestProject;

/// Every file of the repository and its worktree but the objects and the lock.
fn held(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut under = vec![root.to_path_buf()];
    while let Some(at) = under.pop() {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if !path.ends_with(".git/objects") && !path.ends_with(".specforge") {
                    under.push(path);
                }
            } else if !path.ends_with("index.lock") {
                let bytes = std::fs::read(&path).unwrap();
                found.insert(path.strip_prefix(root).unwrap().to_path_buf(), bytes);
            }
        }
    }
    found
}

/// What git holds before the verb runs.
type Before = fn(&TestProject, &Repo);

fn clean(_: &TestProject, _: &Repo) {}
fn dirty(_: &TestProject, repo: &Repo) {
    repo.write("a.txt", "mine\n").write("loose.txt", "loose\n");
}
fn staged(project: &TestProject, repo: &Repo) {
    dirty(project, repo);
    repo.stage(&["a.txt"]);
}
fn stashed(project: &TestProject, repo: &Repo) {
    dirty(project, repo);
    git(project, &["stash", "push"]).exits(0);
}
/// Stopped at a conflict on `a.txt`.
fn picking(project: &TestProject, repo: &Repo) {
    repo.write("a.txt", "clash\n").commit_all("clash");
    git(project, &["cherry-pick", "side"]);
}
fn merging(project: &TestProject, repo: &Repo) {
    repo.write("a.txt", "clash\n").commit_all("clash");
    git(project, &["merge", "side"]);
}
/// The merge's conflict is settled and staged.
fn merged(project: &TestProject, repo: &Repo) {
    merging(project, repo);
    repo.write("a.txt", "settled\n");
    git(project, &["add", "a.txt"]).exits(0);
}

/// A repository on `main`, whose branch `side` changes `a.txt` and adds `s.txt`, and whose branch `old` is behind.
fn repository(before: Before) -> (TestProject, Repo) {
    let (project, repo, first) = committed();
    repo.write("b.txt", "b\n").commit_all("second");
    repo.branch("old", &first).branch("side", &repo.sha("HEAD"));
    git(&project, &["switch", "side"]).exits(0);
    repo.write("a.txt", "side\n").write("s.txt", "s\n");
    repo.commit_all("side");
    git(&project, &["switch", "main"]).exits(0);
    before(&project, &repo);
    (project, repo)
}

#[test]
fn a_verb_git_refuses_under_a_locked_index_moves_nothing() {
    let refused: &[(Before, &[&str])] = &[
        (clean, &["cherry-pick", "side"]),
        (clean, &["cherry-pick", "-n", "side"]),
        (picking, &["cherry-pick", "--abort"]),
        (clean, &["revert", "HEAD"]),
        (clean, &["revert", "-n", "HEAD"]),
        (clean, &["merge", "side"]),
        (clean, &["merge", "--no-ff", "side"]),
        (clean, &["merge", "--no-commit", "--no-ff", "side"]),
        (clean, &["merge", "--squash", "side"]),
        (dirty, &["add", "a.txt"]),
        (dirty, &["add", "-A"]),
        (clean, &["rm", "b.txt"]),
        (clean, &["rm", "--cached", "b.txt"]),
        (clean, &["switch", "side"]),
        (clean, &["switch", "main"]),
        (clean, &["switch", "-c", "fresh", "--at", "side"]),
        (clean, &["switch", "-c", "fresh", "--at", "HEAD"]),
        (clean, &["reset", "side"]),
        (dirty, &["reset", "HEAD"]),
        (clean, &["reset", "--hard", "side", "--yes"]),
        (dirty, &["restore", "a.txt"]),
        (staged, &["restore", "--staged", "a.txt"]),
        (staged, &["restore", "-S", "-W", "-s", "side", "a.txt"]),
        (merging, &["restore", "--ours", "a.txt"]),
        (dirty, &["stash", "push"]),
        (dirty, &["stash", "push", "-u"]),
        (stashed, &["stash", "pop"]),
        (staged, &["commit", "-m", "x"]),
        (dirty, &["commit", "-m", "x", "--", "a.txt"]),
        (dirty, &["commit", "-a", "-m", "x"]),
        (clean, &["commit", "--allow-empty", "-m", "x"]),
        (merged, &["commit", "-m", "x"]),
    ];
    let mut wrong = Vec::new();
    for (before, args) in refused {
        let (project, repo) = repository(*before);
        std::fs::write(repo.git_dir().join("index.lock"), "").unwrap();
        let was = held(project.root());
        let answer = git(&project, args).exits(1);
        if !answer.stdout.contains("the index is locked") {
            wrong.push(format!("{args:?} says {}", answer.stdout));
        }
        let is = held(project.root());
        let moved: Vec<_> = was
            .iter()
            .chain(&is)
            .filter(|(path, _)| was.get(*path) != is.get(*path))
            .map(|(path, _)| path)
            .collect();
        if !moved.is_empty() {
            wrong.push(format!("{args:?} moved {moved:?}"));
        }
        assert!(repo.git_dir().join("index.lock").exists(), "{args:?}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_verb_git_allows_under_a_locked_index_moves_what_git_moves() {
    let branch = [
        "HEAD",
        "logs/HEAD",
        "logs/refs/heads/fresh",
        "refs/heads/fresh",
    ];
    let allowed: &[(Before, &[&str], &[&str])] = &[
        (clean, &["switch", "-c", "fresh"], &branch),
        (dirty, &["switch", "-c", "fresh"], &branch),
        (
            clean,
            &["reset", "--soft", "side"],
            &[
                "ORIG_HEAD",
                "logs/HEAD",
                "logs/refs/heads/main",
                "refs/heads/main",
            ],
        ),
        (clean, &["merge", "old"], &["ORIG_HEAD"]),
        (
            picking,
            &["cherry-pick", "--quit"],
            &["CHERRY_PICK_HEAD", "MERGE_MSG"],
        ),
        (
            clean,
            &["branch", "create", "fresh"],
            &["logs/refs/heads/fresh", "refs/heads/fresh"],
        ),
        (clean, &["branch", "delete", "old"], &["refs/heads/old"]),
        (clean, &["tag", "t1"], &["refs/tags/t1"]),
        (clean, &["worktree", "prune"], &[]),
    ];
    for (before, args, moves) in allowed {
        let (project, repo) = repository(*before);
        std::fs::write(repo.git_dir().join("index.lock"), "").unwrap();
        let was = held(project.root());
        git(&project, args).exits(0);
        let is = held(project.root());
        let mut moved: Vec<String> = was
            .keys()
            .chain(is.keys())
            .filter(|path| was.get(*path) != is.get(*path))
            .map(|path| path.strip_prefix(".git").unwrap_or(path))
            .map(|path| path.to_str().unwrap().replace('\\', "/"))
            .collect();
        moved.sort();
        moved.dedup();
        assert_eq!(moved, *moves, "{args:?}");
        assert!(repo.git_dir().join("index.lock").exists(), "{args:?}");
    }
}

/// As git: a commit made after the switch would conclude the merge on the other branch.
#[test]
fn a_switch_in_the_middle_of_a_merge_is_refused() {
    for before in [merging as Before, merged, picking] {
        for args in [
            &["switch", "side"][..],
            &["switch", "-c", "fresh"],
            &["switch", "-c", "fresh", "--at", "side"],
        ] {
            let (project, _repo) = repository(before);
            let was = held(project.root());
            let refused = git(&project, args).exits(1);
            assert!(refused.stdout.contains("in progress"), "{}", refused.stdout);
            assert_eq!(was, held(project.root()), "{args:?}");
        }
    }
}
