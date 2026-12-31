//! What a writing verb needs is taken before its first change (D-36(7)(8)): a lock another git holds, or a git directory
//! that cannot be written, refuses it with nothing moved and the lock's path in the reason; and where git needs no lock,
//! one that is held stops nothing.

use specforge_common::slashes;
use specforge_effects::git::{
    Committed, Git, GitError, GitPlace, HeldIndex, Merging, Picking, Recording, Removal, ResetMode,
    Restoring, Sha, Staging, SwitchTo,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::locked::held;
use super::place;
use super::racy::side;

type Verb = fn(&Gix, &GitPlace, &Sha) -> Result<(), GitError>;

const FORCED: Merging = Merging {
    fast_forward: Some(false),
    message: String::new(),
    name: String::new(),
    squash: false,
    no_commit: false,
};

/// Each verb that moves `HEAD` or its branch.
const MOVES: &[(&str, Verb)] = &[
    ("commit", |git, at, _| {
        git.commit_index(
            at,
            "x",
            &Recording {
                allow_empty: true,
                ..Recording::default()
            },
        )
        .map(drop)
    }),
    ("reset --soft", |git, at, side| {
        git.reset(at, side, "side", ResetMode::Soft)
    }),
    ("reset", |git, at, side| {
        git.reset(at, side, "side", ResetMode::Mixed)
    }),
    ("reset --hard", |git, at, side| {
        git.reset(at, side, "side", ResetMode::Hard)
    }),
    ("merge", |git, at, side| {
        git.merge(at, side, &FORCED).map(drop)
    }),
    ("merge --ff", |git, at, side| {
        git.merge(at, side, &Merging::default()).map(drop)
    }),
    ("cherry-pick", |git, at, side| {
        git.pick(at, side, false, Picking::Recorded).map(drop)
    }),
    ("revert", |git, at, _| {
        let head = git.commit(at, "HEAD")?.expect("a commit");
        git.pick(at, &head, true, Picking::Recorded).map(drop)
    }),
    ("stash push", |git, at, _| {
        git.stash_push(at, None, true).map(drop)
    }),
    ("cherry-pick --abort", |git, at, _| {
        git.pick_end(at, true).map(drop)
    }),
];

/// Each verb that moves `HEAD` alone.
const SWITCHES: &[(&str, Verb)] = &[
    ("switch", |git, at, _| {
        git.switch(at, "side", SwitchTo::Existing)
    }),
    ("switch -c", |git, at, _| {
        git.switch(at, "fresh", SwitchTo::MadeHere)
    }),
    ("switch -c --at", |git, at, side| {
        git.switch(at, "fresh", SwitchTo::MadeAt(side, "side"))
    }),
];

/// Each other verb that writes the index or the files.
const WRITES: &[(&str, Verb)] = &[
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
        git.remove(
            at,
            &["b.txt".into()],
            Removal {
                force: true,
                ..Removal::default()
            },
        )
        .map(drop)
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
    ("cherry-pick -n", |git, at, side| {
        git.pick(at, side, false, Picking::Staged).map(drop)
    }),
    ("merge --squash", |git, at, side| {
        git.merge(
            at,
            side,
            &Merging {
                squash: true,
                ..Merging::default()
            },
        )
        .map(drop)
    }),
    ("stash pop", |git, at, _| git.stash_pop(at, 0).map(drop)),
];

/// A repository `verb` can run in, on `main`, whose branch `side` is one commit ahead.
fn ready(dir: &std::path::Path, verb: &str) -> (Repo, GitPlace, Sha) {
    let repo = Repo::init(dir);
    repo.write("a.txt", "one\n")
        .write("b.txt", "b\n")
        .commit_all("first");
    repo.write("b.txt", "bb\n").commit_all("second");
    let side = Sha::new(side(&repo));
    let (git, place) = (Gix::default(), place(&repo));
    match verb {
        "stash push" | "add" => {
            repo.write("a.txt", "changed\n").write("loose.txt", "x\n");
        }
        "stash pop" => {
            repo.write("a.txt", "changed\n");
            git.stash_push(&place, None, false).unwrap();
        }
        // picked onto a commit that adds the same file: the pick stops at the conflict
        "cherry-pick --abort" => {
            repo.write("d.txt", "clash\n").commit_all("clash");
            git.pick(&place, &side, false, Picking::Recorded).unwrap();
        }
        _ => {}
    }
    (repo, place, side)
}

/// What is wrong with `verb`'s answer: it was to refuse, name `named`, and move nothing.
fn refused(
    verb: &str,
    run: Verb,
    repo: &Repo,
    place: &GitPlace,
    side: &Sha,
    named: &str,
) -> Vec<String> {
    let before = held(repo.dir());
    let mut wrong = Vec::new();
    match run(&Gix::default(), place, side) {
        Err(GitError(said)) if slashes(&said).contains(named) => {}
        answered => wrong.push(format!("{verb}, {named}: {answered:?}")),
    }
    let after = held(repo.dir());
    for path in before.keys().chain(after.keys()) {
        if before.get(path) != after.get(path) {
            wrong.push(format!("{verb}, {named}: moved {path:?}"));
        }
    }
    wrong
}

#[test]
fn a_lock_of_head_or_its_branch_refuses_what_moves_it_before_anything_moves() {
    let mut wrong = Vec::new();
    let both: &[&str] = &["HEAD.lock", "refs/heads/main.lock"];
    for (verbs, locks) in [(MOVES, both), (SWITCHES, &both[..1])] {
        for (verb, run) in verbs {
            for lock in locks {
                let dir = tempfile::tempdir().unwrap();
                let (repo, place, side) = ready(dir.path(), verb);
                std::fs::write(repo.git_dir().join(lock), "").unwrap();
                wrong.extend(refused(verb, *run, &repo, &place, &side, lock));
                assert!(repo.git_dir().join(lock).exists(), "{verb} took {lock}");
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// git makes a loose ref and leaves `packed-refs` alone; deleting one rewrites it.
#[test]
fn a_lock_of_the_packed_refs_stops_a_deletion_alone() {
    let made: &[(&str, Verb)] = &[
        ("branch", |git, at, side| {
            git.branch_create(at, "fresh", side, "side")
        }),
        ("tag", |git, at, side| {
            git.tag(at, "t", side, None).map(drop)
        }),
        ("tag -m", |git, at, side| {
            git.tag(at, "t", side, Some("m\n")).map(drop)
        }),
        ("switch -c", |git, at, _| {
            git.switch(at, "fresh", SwitchTo::MadeHere)
        }),
        ("switch -c --at", |git, at, side| {
            git.switch(at, "fresh", SwitchTo::MadeAt(side, "side"))
        }),
        ("commit", MOVES[0].1),
    ];
    for (verb, run) in made {
        let dir = tempfile::tempdir().unwrap();
        let (repo, place, side) = ready(dir.path(), verb);
        std::fs::write(repo.git_dir().join("packed-refs.lock"), "").unwrap();
        run(&Gix::default(), &place, &side).unwrap_or_else(|e| panic!("{verb}: {e:?}"));
    }
    let dir = tempfile::tempdir().unwrap();
    let (repo, place, side) = ready(dir.path(), "");
    std::fs::write(repo.git_dir().join("packed-refs.lock"), "").unwrap();
    let wrong = refused(
        "branch delete",
        |git, at, _| git.branch_delete(at, "side").map(drop),
        &repo,
        &place,
        &side,
        "packed-refs.lock",
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_lock_of_the_stash_refuses_a_push_and_a_pop_with_nothing_moved() {
    let verbs: &[(&str, Verb)] = &[
        ("stash push", |git, at, _| {
            git.stash_push(at, None, true).map(drop)
        }),
        ("stash pop", |git, at, _| git.stash_pop(at, 0)),
    ];
    let mut wrong = Vec::new();
    for (verb, run) in verbs {
        let dir = tempfile::tempdir().unwrap();
        let (repo, place, side) = ready(dir.path(), verb);
        std::fs::write(repo.git_dir().join("refs/stash.lock"), "").unwrap();
        wrong.extend(refused(verb, *run, &repo, &place, &side, "refs/stash.lock"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A branch's own lock is named by what makes or deletes it.
#[test]
fn a_lock_of_another_branch_is_named_by_what_writes_it() {
    let verbs: &[(&str, Verb)] = &[
        ("branch", |git, at, side| {
            git.branch_create(at, "side", side, "side").map(drop)
        }),
        ("branch delete", |git, at, _| {
            git.branch_delete(at, "side").map(drop)
        }),
        ("switch -c", |git, at, _| {
            git.switch(at, "side", SwitchTo::MadeHere)
        }),
        ("switch -c --at", |git, at, side| {
            git.switch(at, "side", SwitchTo::MadeAt(side, "side"))
        }),
    ];
    let mut wrong = Vec::new();
    for (verb, run) in verbs {
        let dir = tempfile::tempdir().unwrap();
        let (repo, place, side) = ready(dir.path(), verb);
        if *verb != "branch delete" {
            Gix::default().branch_delete(&place, "side").unwrap();
        }
        std::fs::write(repo.git_dir().join("refs/heads/side.lock"), "").unwrap();
        wrong.extend(refused(
            verb,
            *run,
            &repo,
            &place,
            &side,
            "refs/heads/side.lock",
        ));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The index's lock cannot be made: nothing is changed that needed it.
#[cfg(unix)]
#[test]
fn a_git_directory_that_cannot_be_written_refuses_with_nothing_moved() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut wrong = Vec::new();
    let mode = |repo: &Repo, mode| {
        std::fs::set_permissions(repo.git_dir(), std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let deletes: &[(&str, Verb)] = &[("branch delete", |git, at, _| {
        git.branch_delete(at, "side").map(drop)
    })];
    let verbs = MOVES.iter().chain(SWITCHES).chain(WRITES).chain(deletes);
    for (verb, run) in verbs {
        let dir = tempfile::tempdir().unwrap();
        let (repo, place, side) = ready(dir.path(), verb);
        mode(&repo, 0o555);
        // a user no mode holds (root) proves nothing here
        if std::fs::write(repo.git_dir().join("probe"), "").is_ok() {
            return;
        }
        wrong.extend(refused(verb, *run, &repo, &place, &side, ".lock"));
        mode(&repo, 0o755);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Held, staged into and dropped, the index is as it was; two holds never meet; and the copy a killed process left beside
/// the lock is no obstacle.
#[test]
fn a_held_index_dropped_is_as_it_was_and_no_other_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, place, _) = ready(dir.path(), "add");
    let git = Gix::default();
    let before = held(dir.path());
    let left = repo.git_dir().join("index.lock.d");
    std::fs::create_dir(&left).unwrap();
    for name in ["index", "index.lock"] {
        std::fs::write(left.join(name), "half").unwrap();
    }
    let staging = Staging {
        add: vec!["loose.txt".into()],
        ..Staging::default()
    };
    {
        let mut index = git.hold_index(&place).unwrap();
        index.stage(&staging).unwrap();
        assert!(index.file().ends_with(".git/index.lock.d/index"));
        let Err(GitError(second)) = git.hold_index(&place).map(drop) else {
            panic!("two hold it");
        };
        assert!(second.contains("the index is locked"), "{second}");
    }
    assert_eq!(before, held(dir.path()));
    let mut index = git.hold_index(&place).unwrap();
    index.stage(&staging).unwrap();
    let made = commit_held(index).unwrap();
    assert_eq!(made.files, ["loose.txt"]);
    assert!(!repo.git_dir().join("index.lock").exists() && !left.exists());
}

/// One that ends touches nothing of the next: each of many is made whole or refused for the lock.
#[test]
fn many_that_hold_the_index_by_turns_never_meet() {
    let dir = tempfile::tempdir().unwrap();
    let (_, place, _) = ready(dir.path(), "add");
    let odd: Vec<String> = std::thread::scope(|scope| {
        let writer = |n: usize| {
            let place = &place;
            scope.spawn(move || {
                let name = format!("turn-{n}.txt");
                let staging = Staging {
                    add: vec![name.clone()],
                    ..Staging::default()
                };
                let mut odd = Vec::new();
                for turn in 0..150 {
                    std::fs::write(place.toplevel.join(&name), format!("{turn}\n")).unwrap();
                    if let Err(GitError(said)) = Gix::default().stage(place, &staging)
                        && !said.contains("the index is locked")
                    {
                        odd.push(said);
                    }
                }
                odd
            })
        };
        let writers = [0, 1, 2, 3].map(writer);
        writers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    assert!(odd.is_empty(), "{} of 600: {:?}", odd.len(), odd.first());
}

/// A path names itself and what is under it, and no other file that a pattern of its text would.
#[test]
fn a_path_is_staged_and_unstaged_by_its_name_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, place, _) = ready(dir.path(), "add");
    let git = Gix::default();
    for name in ["n[1].txt", "n1.txt", "d[1]/in.txt", "d1/in.txt"] {
        repo.write(name, "new\n");
    }
    let named: Vec<String> = vec!["n[1].txt".into(), "d[1]".into()];
    let tracked = || {
        let index = repo.open().index().unwrap();
        let mut paths: Vec<String> = (index.entries().iter())
            .map(|entry| entry.path(&index).to_string())
            .filter(|path| path.contains('1'))
            .collect();
        paths.sort();
        paths
    };
    let staged = |staging: Staging| git.stage(&place, &staging).unwrap();
    staged(Staging {
        add: named.clone(),
        ..Staging::default()
    });
    assert_eq!(tracked(), ["d[1]/in.txt", "n[1].txt"]);
    staged(Staging {
        add: vec!["*".into()],
        ..Staging::default()
    });
    staged(Staging {
        remove: named,
        ..Staging::default()
    });
    assert_eq!(tracked(), ["d1/in.txt", "n1.txt"]);
}

/// What is held is read by the repository's own settings: under `core.filemode = false` a file that turned executable is
/// staged as it was.
#[cfg(unix)]
#[test]
fn a_held_index_keeps_the_repository_s_settings() {
    use std::os::unix::fs::PermissionsExt as _;
    for (filemode, wanted) in [("true", 0o100_755), ("false", 0o100_644)] {
        let dir = tempfile::tempdir().unwrap();
        let (repo, place, _) = ready(dir.path(), "add");
        let config = repo.git_dir().join("config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str(&format!("[core]\n\tfilemode = {filemode}\n"));
        std::fs::write(&config, text).unwrap();
        let file = dir.path().join("a.txt");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let staging = Staging {
            all: true,
            ..Staging::default()
        };
        Gix::default().stage(&place, &staging).unwrap();
        let index = repo.open().index().unwrap();
        let mode = index.entry_by_path("a.txt".into()).unwrap().mode.bits();
        assert_eq!(mode, wanted, "core.filemode = {filemode}");
    }
}

/// The first commit of a repository with no index yet.
#[test]
fn a_repository_with_no_index_is_held_too() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "one\n");
    let _ = std::fs::remove_file(repo.git_dir().join("index"));
    let (git, place) = (Gix::default(), place(&repo));
    drop(git.hold_index(&place).unwrap());
    assert!(!repo.git_dir().join("index").exists());
    let mut index = git.hold_index(&place).unwrap();
    index
        .stage(&Staging {
            add: vec!["a.txt".into()],
            ..Staging::default()
        })
        .unwrap();
    assert_eq!(commit_held(index).unwrap().files, ["a.txt"]);
}

/// The held index recorded, with no hook in between.
fn commit_held(index: Box<dyn HeldIndex + '_>) -> Result<Committed, GitError> {
    let planned = index.planned(&Recording::default())?;
    index.commit("m", &planned)
}
