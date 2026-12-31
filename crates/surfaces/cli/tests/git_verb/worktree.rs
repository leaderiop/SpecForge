//! What the verbs that write files leave alone (ADR 0339, the one door to a worktree's files), typed as a person types
//! them. The adapter's own tests hold each verb to each state.

use super::{committed, git};
use crate::support::TestProject;
use specforge_git::testing::Repo;

fn read(project: &TestProject, path: &str) -> String {
    std::fs::read_to_string(project.root().join(path)).unwrap_or_default()
}

/// A repository inside the worktree, staged by this program, is still there with its history whatever takes its entry
/// away.
#[test]
fn a_repository_inside_the_worktree_outlives_every_verb() {
    let verbs: [&[&str]; 4] = [
        &["reset", "--hard", "HEAD", "--yes"],
        &["stash", "push"],
        &["switch", "--create", "other"],
        &["restore", "--staged", "--worktree", "."],
    ];
    for verb in verbs {
        let (project, _repo, _) = committed();
        let lib = Repo::init(&project.root().join("lib"));
        lib.write("work.txt", "hours of work\n");
        let made = lib.commit_all("work");
        git(&project, &["add", "lib"]).exits(0);
        git(&project, verb).exits(0);
        assert_eq!(
            read(&project, "lib/work.txt"),
            "hours of work\n",
            "{verb:?}"
        );
        assert_eq!(lib.sha("HEAD"), made, "{verb:?}");
    }
    let (project, _repo, _) = committed();
    let lib = Repo::init(&project.root().join("lib"));
    lib.write("work.txt", "hours of work\n");
    lib.commit_all("work");
    git(&project, &["add", "lib"]).exits(0);
    let refused = git(&project, &["rm", "-f", "lib"]).exits(1);
    assert!(refused.stdout.contains("rm --cached"), "{}", refused.stdout);
    git(&project, &["rm", "-f", "--cached", "lib"]).exits(0);
    assert_eq!(read(&project, "lib/work.txt"), "hours of work\n");
}

/// A conflict's markers name the two sides as git does: `HEAD`, and what was typed.
#[test]
fn a_conflict_names_the_side_that_was_typed() {
    let (project, repo, first) = committed();
    repo.branch("side", &first).head_on("side");
    repo.write("a.txt", "theirs\n");
    repo.commit_all("theirs");
    repo.head_on("main").write("a.txt", "ours\n");
    repo.commit_all("ours");
    git(&project, &["merge", "side", "-m", "both"]).exits(1);
    assert_eq!(
        read(&project, "a.txt"),
        "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> side\n"
    );
    let status = git(&project, &["status"]).exits(0).answer();
    assert_eq!(status["entries"][0]["kind"], "unmerged", "{status}");
}
