//! A repository whose index another git holds: every verb that writes the index says that it is locked (D-34(9)) and
//! moves nothing (D-35(9)). A cherry-pick, a revert and a merge clean up after themselves when they are refused, and libgit2 forgets what it had
//! said by then: they answered `no error; code=Locked (-14)`.

use specforge_effects::git::{
    Git, GitError, GitPlace, Merging, Picking, Removal, ResetMode, Restoring, Sha, Staging,
    SwitchTo,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;
use super::racy::side;

/// Each file of the repository at `dir` but the lock and the objects: a ref, `HEAD`, a reflog, the index, a state file, a
/// file of the worktree.
pub(super) fn held(
    dir: &std::path::Path,
) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    let mut under = vec![dir.to_path_buf()];
    while let Some(at) = under.pop() {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if !path.ends_with(".git/objects") {
                    under.push(path);
                }
            } else if !path.ends_with("index.lock") {
                let bytes = std::fs::read(&path).unwrap();
                found.insert(path.strip_prefix(dir).unwrap().to_path_buf(), bytes);
            }
        }
    }
    found
}

type Verb = fn(&Gix, &GitPlace, &Sha) -> Result<(), GitError>;

#[test]
fn a_locked_index_is_named_by_every_verb_that_writes_it() {
    let verbs: &[(&str, Verb)] = &[
        ("cherry-pick", |git, at, side| {
            git.pick(at, side, false, Picking::Recorded).map(drop)
        }),
        ("cherry-pick -n", |git, at, side| {
            git.pick(at, side, false, Picking::Staged).map(drop)
        }),
        ("revert", |git, at, _| {
            let head = git.commit(at, "HEAD")?.expect("a commit");
            git.pick(at, &head, true, Picking::Recorded).map(drop)
        }),
        ("revert -n", |git, at, _| {
            let head = git.commit(at, "HEAD")?.expect("a commit");
            git.pick(at, &head, true, Picking::Staged).map(drop)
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
        ("switch", |git, at, _| {
            git.switch(at, "side", SwitchTo::Existing)
        }),
        ("switch -c, elsewhere", |git, at, side| {
            git.switch(at, "fresh", SwitchTo::MadeAt(side, "side"))
        }),
        ("commit", |git, at, _| git.hold_index(at).map(drop)),
        ("reset", |git, at, side| {
            git.reset(at, side, "side", ResetMode::Mixed)
        }),
        ("reset --hard", |git, at, side| {
            git.reset(at, side, "side", ResetMode::Hard)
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
        ("restore --source", |git, at, side| {
            let restoring = Restoring {
                staged: true,
                worktree: true,
                source: Some(side.clone()),
                ..Restoring::default()
            };
            git.restore(at, &["a.txt".into()], &restoring)
        }),
        ("stash push", |git, at, _| {
            git.stash_push(at, None, false).map(drop)
        }),
        ("stash push -u", |git, at, _| {
            git.stash_push(at, None, true).map(drop)
        }),
        ("stash pop", |git, at, _| git.stash_pop(at, 0).map(drop)),
        ("cherry-pick --abort", |git, at, _| {
            git.pick_end(at, true).map(drop)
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
        if ["add", "stash push", "stash push -u", "stash pop", "restore"].contains(verb) {
            repo.write("a.txt", "changed\n").write("loose.txt", "x\n");
        }
        let place = place(&repo);
        let git = Gix::default();
        match *verb {
            "stash pop" => git.stash_push(&place, None, false).map(drop).unwrap(),
            // picked onto a commit that adds the same file: the pick stops at the conflict
            "cherry-pick --abort" => {
                repo.write("d.txt", "clash\n").commit_all("clash");
                git.pick(&place, &side, false, Picking::Recorded).unwrap();
            }
            _ => {}
        }
        let lock = repo.git_dir().join("index.lock");
        std::fs::write(&lock, "").unwrap();
        let before = held(dir.path());
        match run(&git, &place, &side) {
            Err(GitError(said)) if said.contains("the index is locked") => {}
            answered => silent.push(format!("{verb}: {answered:?}")),
        }
        let after = held(dir.path());
        for (path, was) in before.iter().chain(&after) {
            if before.get(path) != after.get(path) {
                silent.push(format!("{verb}: moved {path:?} from {was:?}"));
            }
        }
        assert!(lock.exists(), "{verb} took another's lock");
    }
    assert!(silent.is_empty(), "{silent:#?}");
}
