//! A repository whose index another git holds: every verb that writes the index says that it is locked (D-34(9)). A
//! cherry-pick, a revert and a merge clean up after themselves when they are refused, and libgit2 forgets what it had
//! said by then: they answered `no error; code=Locked (-14)`.

use specforge_effects::git::{
    Git, GitError, GitPlace, Merging, Removal, ResetMode, Restoring, Sha, Staging,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;
use super::racy::side;

type Verb = fn(&Gix, &GitPlace, &Sha) -> Result<(), GitError>;

#[test]
fn a_locked_index_is_named_by_every_verb_that_writes_it() {
    let verbs: &[(&str, Verb)] = &[
        ("cherry-pick", |git, at, side| {
            git.pick(at, side, false, true).map(drop)
        }),
        ("cherry-pick -n", |git, at, side| {
            git.pick(at, side, false, false).map(drop)
        }),
        ("revert", |git, at, _| {
            let head = git.commit(at, "HEAD")?.expect("a commit");
            git.pick(at, &head, true, true).map(drop)
        }),
        ("revert -n", |git, at, _| {
            let head = git.commit(at, "HEAD")?.expect("a commit");
            git.pick(at, &head, true, false).map(drop)
        }),
        ("merge", |git, at, side| {
            let merging = Merging {
                fast_forward: Some(false),
                message: "m".into(),
                ..Merging::default()
            };
            git.merge(at, side, &merging).map(drop)
        }),
        ("merge --ff", |git, at, side| {
            git.merge(at, side, &Merging::default()).map(drop)
        }),
        ("merge --no-commit", |git, at, side| {
            let merging = Merging {
                fast_forward: Some(false),
                no_commit: true,
                ..Merging::default()
            };
            git.merge(at, side, &merging).map(drop)
        }),
        ("merge --squash", |git, at, side| {
            let merging = Merging {
                squash: true,
                ..Merging::default()
            };
            git.merge(at, side, &merging).map(drop)
        }),
        ("add", |git, at, _| {
            git.stage(
                at,
                &Staging {
                    all: true,
                    ..Staging::default()
                },
            )
        }),
        ("rm", |git, at, _| {
            let removal = Removal {
                force: true,
                ..Removal::default()
            };
            git.remove(at, &["b.txt".into()], removal).map(drop)
        }),
        ("switch", |git, at, _| git.switch(at, "side")),
        ("reset", |git, at, side| {
            git.reset(at, side, ResetMode::Mixed)
        }),
        ("reset --hard", |git, at, side| {
            git.reset(at, side, ResetMode::Hard)
        }),
        ("restore", |git, at, _| {
            git.restore(
                at,
                &["a.txt".into()],
                &Restoring {
                    worktree: true,
                    ..Restoring::default()
                },
            )
        }),
        ("restore --staged", |git, at, _| {
            git.restore(
                at,
                &["a.txt".into()],
                &Restoring {
                    staged: true,
                    ..Restoring::default()
                },
            )
        }),
        ("stash push", |git, at, _| {
            git.stash_push(at, None, false).map(drop)
        }),
    ];
    let mut silent = Vec::new();
    for (verb, run) in verbs {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::init(dir.path());
        repo.write("a.txt", "one\n");
        repo.write("b.txt", "b\n");
        repo.commit_all("first");
        repo.write("b.txt", "bb\n");
        repo.commit_all("second");
        let side = Sha::new(side(&repo));
        if ["add", "stash push", "restore"].contains(verb) {
            repo.write("a.txt", "changed\n");
        }
        let place = place(&repo);
        let lock = repo.git_dir().join("index.lock");
        std::fs::write(&lock, "").unwrap();
        let head = repo.sha("HEAD");
        match run(&Gix::default(), &place, &side) {
            Err(GitError(said)) if said.contains("the index is locked") => {}
            answered => silent.push(format!("{verb}: {answered:?}")),
        }
        if repo.sha("HEAD") != head {
            silent.push(format!("{verb}: moved HEAD"));
        }
        assert!(lock.exists(), "{verb} took another's lock");
    }
    assert!(silent.is_empty(), "{silent:#?}");
}
