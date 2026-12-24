//! The one door to a worktree's files (ADR 0339 D5): what each verb leaves alone, as git does. Every repository here is a
//! throwaway one, since these verbs delete files.

use std::path::Path;

use specforge_effects::git::{
    Git, GitError, GitPlace, Located, Merging, Recording, Removal, ResetMode, Restoring, Sha,
    Staging, SwitchTo,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;

const MINE: &str = "my own work, in no commit\n";

/// `main` and `side` from one commit: `side` changes `a.txt`, adds `new.txt` and has no `c.txt`; `main` changes `b.txt`.
fn forked() -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    for name in ["a.txt", "b.txt", "c.txt", "dir/one", "dir/two"] {
        repo.write(name, format!("{name}\n"));
    }
    let first = repo.commit_all("first");
    repo.branch("side", &first).head_on("side");
    repo.write("a.txt", "side\n")
        .write("new.txt", "new\n")
        .delete("c.txt");
    repo.commit_all("side");
    repo.head_on("main")
        .write("a.txt", "a.txt\n")
        .write("b.txt", "two\n")
        .write("c.txt", "c.txt\n")
        .delete("new.txt");
    repo.commit_all("second");
    (dir, repo)
}

/// One more commit on `side`, of what `change` does to its files; back on `main` after it.
fn on_side(repo: &Repo, change: impl FnOnce(&Repo)) {
    let git = Gix::default();
    (git.switch(&place(repo), "side", SwitchTo::Existing)).unwrap();
    change(repo);
    repo.commit_all("more");
    (git.switch(&place(repo), "main", SwitchTo::Existing)).unwrap();
}

type Verb = fn(&GitPlace, &Repo) -> Result<(), GitError>;

fn everything() -> Vec<String> {
    vec!["*".into()]
}

fn side(repo: &Repo) -> Sha {
    Sha::new(repo.sha("side"))
}

/// Each verb that writes files.
const VERBS: &[(&str, Verb)] = &[
    ("reset --hard HEAD", |at, repo| {
        Gix::default().reset(at, &Sha::new(repo.sha("HEAD")), ResetMode::Hard)
    }),
    ("reset --hard side", |at, repo| {
        Gix::default().reset(at, &side(repo), ResetMode::Hard)
    }),
    ("switch side", |at, _| {
        Gix::default().switch(at, "side", SwitchTo::Existing)
    }),
    ("merge side", |at, repo| {
        let merging = Merging {
            message: "m\n".into(),
            name: "side".into(),
            ..Merging::default()
        };
        Gix::default().merge(at, &side(repo), &merging).map(drop)
    }),
    ("cherry-pick side", |at, repo| {
        Gix::default().pick(at, &side(repo), false, true).map(drop)
    }),
    ("cherry-pick -n side", |at, repo| {
        Gix::default().pick(at, &side(repo), false, false).map(drop)
    }),
    ("revert HEAD", |at, repo| {
        let head = Sha::new(repo.sha("HEAD"));
        Gix::default().pick(at, &head, true, true).map(drop)
    }),
    ("restore .", |at, _| {
        Gix::default().restore(at, &everything(), &Restoring::default())
    }),
    ("restore -S -W .", |at, _| {
        let both = Restoring {
            staged: true,
            worktree: true,
            ..Restoring::default()
        };
        Gix::default().restore(at, &everything(), &both)
    }),
    ("stash push", |at, _| {
        Gix::default().stash_push(at, None, false).map(drop)
    }),
    ("stash push -u", |at, _| {
        Gix::default().stash_push(at, None, true).map(drop)
    }),
    ("rm -r -f .", |at, _| {
        let removal = Removal {
            recursive: true,
            force: true,
            ..Removal::default()
        };
        (Gix::default().remove(at, &everything(), removal)).map(drop)
    }),
];

/// The flag of `path`'s entry set in the index of `repo`, as `git update-index` sets it.
fn flag(repo: &Repo, path: &str, skip: bool) {
    let own = git2::Repository::open(repo.dir()).unwrap();
    let mut index = own.index().unwrap();
    let mut entry = index.get_path(Path::new(path), 0).unwrap();
    match skip {
        true => entry.flags_extended |= git2::IndexEntryExtendedFlag::SKIP_WORKTREE.bits(),
        false => entry.flags |= git2::IndexEntryFlag::VALID.bits(),
    }
    index.add(&entry).unwrap();
    index.write().unwrap();
}

/// The paths the index of `repo` leaves out of the worktree.
fn skipped(repo: &Repo) -> Vec<String> {
    let own = git2::Repository::open(repo.dir()).unwrap();
    let skip = git2::IndexEntryExtendedFlag::SKIP_WORKTREE.bits();
    (own.index().unwrap().iter())
        .filter(|entry| entry.flags_extended & skip != 0)
        .map(|entry| String::from_utf8(entry.path).unwrap())
        .collect()
}

/// What the index of `repo` stages against `HEAD`, `<letter> <path>`.
fn staged(repo: &Repo) -> Vec<String> {
    let own = git2::Repository::open(repo.dir()).unwrap();
    let head = own.head().unwrap().peel_to_tree().unwrap();
    let diff = own.diff_tree_to_index(Some(&head), None, None).unwrap();
    diff.deltas()
        .map(|delta| {
            let path = delta.new_file().path().unwrap().display().to_string();
            format!("{:?} {path}", delta.status())
        })
        .collect()
}

fn read(at: &Path) -> Option<String> {
    std::fs::read_to_string(at).ok()
}

/// A repository inside the worktree at `lib`, one commit in it, a file of its own changed and one new.
fn inner(repo: &Repo) -> Repo {
    let lib = Repo::init(&repo.dir().join("lib"));
    lib.write("work.txt", "hours of work\n");
    lib.commit_all("work");
    lib.write("work.txt", MINE).write("notes.txt", MINE);
    lib
}

fn commit(repo: &Repo) {
    let recording = Recording::default();
    (Gix::default().commit_index(&place(repo), "with lib\n", &recording)).unwrap();
}

fn stage(repo: &Repo, path: &str) {
    let staging = Staging {
        add: vec![path.into()],
        ..Staging::default()
    };
    Gix::default().stage(&place(repo), &staging).unwrap();
}

/// RR22-01: an entry for it goes with the verb; the folder, its `.git` and its files never do.
#[test]
fn no_verb_deletes_a_repository_inside_the_worktree() {
    for committed in [false, true] {
        for (name, verb) in VERBS {
            let (_dir, repo) = forked();
            let lib = inner(&repo);
            stage(&repo, "lib");
            if committed {
                commit(&repo);
            }
            let _ = verb(&place(&repo), &repo);
            for file in ["work.txt", "notes.txt"] {
                assert_eq!(
                    read(&lib.dir().join(file)).as_deref(),
                    Some(MINE),
                    "{name}, committed: {committed}: {file}"
                );
            }
            assert_eq!(
                lib.open().head_commit().unwrap().message_raw().unwrap(),
                "work",
                "{name}, committed: {committed}: its history"
            );
        }
    }
}

/// RR22-01, for the one that says where its repository is in a file.
#[test]
fn no_verb_deletes_the_files_of_a_submodule() {
    for (name, verb) in VERBS {
        let (_dir, repo) = forked();
        let modules = repo.git_dir().join("modules/lib");
        std::fs::create_dir_all(modules.parent().unwrap()).unwrap();
        let lib = Repo::init_separate(&repo.dir().join("lib"), &modules);
        lib.write("work.txt", "hours of work\n");
        let at = lib.commit_all("work");
        lib.write("work.txt", MINE).write("notes.txt", MINE);
        repo.gitlink("lib", &at);
        commit(&repo);
        let _ = verb(&place(&repo), &repo);
        for file in ["work.txt", "notes.txt"] {
            assert_eq!(
                read(&lib.dir().join(file)).as_deref(),
                Some(MINE),
                "{name}: {file}"
            );
        }
        assert!(lib.dir().join(".git").is_file(), "{name}");
    }
}

/// RR22-01: a file of the other side goes where the repository is, so nothing moves; a merge gives the file another name,
/// as git does.
#[test]
fn a_file_that_goes_where_a_repository_is_refuses_the_verb() {
    let (_dir, repo) = forked();
    on_side(&repo, |repo| _ = repo.write("lib", "a file\n"));
    let lib = inner(&repo);
    for (name, verb) in &VERBS[1..3] {
        let refused = verb(&place(&repo), &repo).unwrap_err();
        assert!(refused.0.contains("lib"), "{name}: {refused}");
        assert_eq!(read(&lib.dir().join("notes.txt")).as_deref(), Some(MINE));
        assert_eq!(read(&repo.dir().join("b.txt")).as_deref(), Some("two\n"));
    }
    stage(&repo, "lib");
    commit(&repo);
    let merging = Merging {
        name: "side".into(),
        ..Merging::default()
    };
    let merged = (Gix::default().merge(&place(&repo), &side(&repo), &merging)).unwrap();
    let paths: Vec<&str> = merged.conflicts.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["lib", "lib~side"]);
    assert_eq!(read(&lib.dir().join("notes.txt")).as_deref(), Some(MINE));
    assert_eq!(
        read(&repo.dir().join("lib~side")).as_deref(),
        Some("a file\n")
    );
}

/// As git: back on a branch whose commit has the repository, its folder is where it was left.
#[test]
fn a_switch_away_and_back_finds_the_repository_where_it_is() {
    let (_dir, repo) = forked();
    let lib = inner(&repo);
    stage(&repo, "lib");
    commit(&repo);
    for branch in ["side", "main"] {
        (Gix::default().switch(&place(&repo), branch, SwitchTo::Existing)).unwrap();
        assert_eq!(read(&lib.dir().join("notes.txt")).as_deref(), Some(MINE));
        assert_eq!(staged(&repo), [""; 0], "{branch}");
    }
}

/// A file where the other side has a folder, and back.
#[test]
fn a_file_and_a_folder_take_each_other_s_place() {
    let (dir, repo) = forked();
    on_side(&repo, |repo| {
        repo.delete("a.txt").write("a.txt/in", "in\n");
    });
    for (branch, file, text) in [("side", "a.txt/in", "in\n"), ("main", "a.txt", "a.txt\n")] {
        (Gix::default().switch(&place(&repo), branch, SwitchTo::Existing)).unwrap();
        let there = read(&dir.path().join(file));
        assert_eq!(there.as_deref(), Some(text), "{branch}");
        let status = Gix::default().status(&place(&repo)).unwrap();
        assert_eq!(status.entries, [], "{branch}");
    }
}

/// As git, which writes a file again whose name on the disk is not the index's, where the disk takes the two for one.
#[test]
fn a_file_renamed_by_its_case_alone_gets_its_name_back() {
    let (dir, repo) = forked();
    let folds = dir.path().join("A.TXT").exists();
    repo.config(&format!("[core]\n\tignorecase = {folds}\n"));
    for verb in ["reset", "restore"] {
        let renamed = dir.path().join("A.txt");
        std::fs::rename(dir.path().join("a.txt"), &renamed).unwrap();
        // git looks only at a file whose times the index does not have
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let file = std::fs::File::options().write(true).open(&renamed).unwrap();
        file.set_modified(long_ago).unwrap();
        match verb {
            "reset" => VERBS[0].1(&place(&repo), &repo).unwrap(),
            _ => VERBS[7].1(&place(&repo), &repo).unwrap(),
        }
        let names: Vec<_> = (std::fs::read_dir(dir.path()).unwrap())
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(
            names.iter().any(|name| name == "a.txt"),
            "{verb}: {names:?}"
        );
        let _ = std::fs::remove_file(dir.path().join("A.txt"));
        VERBS[0].1(&place(&repo), &repo).unwrap();
    }
}

/// RR22-02: git's `rm --cached` leaves a file that is nobody's but the person's.
#[test]
fn a_file_taken_out_of_the_index_is_no_verb_s_to_delete() {
    let taken = |path: &str| {
        let (dir, repo) = forked();
        let removal = Removal {
            cached: true,
            ..Removal::default()
        };
        (Gix::default().remove(&place(&repo), &[path.into()], removal)).unwrap();
        repo.write(path, MINE);
        (dir, repo)
    };
    for (name, verb) in VERBS {
        // git too writes over the file when both the index and the files come back from the commit that has it
        let paths: &[&str] = match *name {
            "restore -S -W ." | "reset --hard HEAD" => &[],
            "reset --hard side" => &["c.txt"],
            _ => &["a.txt", "b.txt", "c.txt"],
        };
        for path in paths {
            let (_dir, repo) = taken(path);
            let _ = verb(&place(&repo), &repo);
            let kept = read(&repo.dir().join(path));
            // set aside: the stash has it
            if name.starts_with("stash") && kept.as_deref() != Some(MINE) {
                Gix::default().stash_pop(&place(&repo), 0).unwrap();
            }
            assert_eq!(
                read(&repo.dir().join(path)).as_deref(),
                Some(MINE),
                "{name}: {path}"
            );
        }
    }
}

/// RR22-03: the file and its flag, whatever changed beside it.
#[test]
fn an_edit_under_skip_worktree_stays_with_its_flag() {
    for path in ["a.txt", "b.txt", "c.txt"] {
        for (name, verb) in VERBS {
            let (_dir, repo) = forked();
            flag(&repo, path, true);
            repo.write(path, MINE).write("dir/one", "changed\n");
            let _ = verb(&place(&repo), &repo);
            assert_eq!(
                read(&repo.dir().join(path)).as_deref(),
                Some(MINE),
                "{name}: {path}"
            );
            assert_eq!(skipped(&repo), [path], "{name}: {path}");
        }
    }
}

/// As git, whose reset writes over an edit it was told to assume away, but whose merge and switch do not.
#[test]
fn an_edit_assumed_away_refuses_what_would_change_the_file() {
    for (name, verb) in &VERBS[2..6] {
        let (_dir, repo) = forked();
        flag(&repo, "a.txt", false);
        repo.write("a.txt", MINE);
        let refused = verb(&place(&repo), &repo).unwrap_err();
        assert!(refused.0.contains("a.txt"), "{name}: {refused}");
        assert_eq!(read(&repo.dir().join("a.txt")).as_deref(), Some(MINE));
        assert_eq!(read(&repo.dir().join("new.txt")), None, "{name}");
    }
}

/// As git: what is staged of a new file is stashed though its file is gone.
#[test]
fn a_stash_holds_a_new_file_that_is_staged_and_gone() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "one\n");
    repo.commit_all("first");
    let (git, place) = (Gix::default(), place(&repo));
    repo.write("fresh.txt", "staged work\n");
    stage(&repo, "fresh.txt");
    std::fs::remove_file(dir.path().join("fresh.txt")).unwrap();
    assert!(git.stash_push(&place, None, false).unwrap().is_some());
    git.stash_pop(&place, 0).unwrap();
    let back = std::fs::read_to_string(dir.path().join("fresh.txt")).unwrap();
    assert_eq!(back, "staged work\n");
}

/// The attributes of a folder say how every file of it is written, the ones named before `.gitattributes` too, in a
/// worktree and in a clone libgit2 writes whole.
#[test]
fn a_new_worktree_and_a_clone_write_each_file_by_its_attributes() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(&dir.path().join("from"));
    for name in ["+page.txt", "z.txt", "d/(one).txt", "d/z.txt"] {
        repo.write(name, "x\ny\n");
    }
    repo.write(
        ".gitattributes",
        "*.txt text eol=crlf\n.gitattributes text eol=crlf\n",
    );
    let first = repo.commit_all("first");
    let (git, place) = (Gix::default(), place(&repo));
    git.branch_create(&place, "side", &Sha::new(first.as_str()))
        .unwrap();
    let made = [dir.path().join("worktree"), dir.path().join("clone")];
    git.worktree_add(&place, &made[0], "side").unwrap();
    git.clone_local(&place, &made[1]).unwrap();
    for top in &made {
        for name in ["+page.txt", "z.txt", "d/(one).txt", "d/z.txt"] {
            let text = std::fs::read_to_string(top.join(name)).unwrap();
            assert_eq!(text, "x\r\ny\r\n", "{}", top.join(name).display());
        }
        let attributes = std::fs::read_to_string(top.join(".gitattributes")).unwrap();
        assert!(attributes.ends_with("crlf\r\n"), "{attributes:?}");
        let Located::Repo(at) = git.locate(top) else {
            panic!("a repository");
        };
        assert!(git.status(&at).unwrap().entries.is_empty());
    }
}

/// RR22-04: whatever the index held, `reset --hard` leaves it the target's tree.
#[test]
fn a_hard_reset_leaves_the_index_of_its_target() {
    type State = (&'static str, fn(&Repo));
    let states: &[State] = &[
        ("taken out", |repo| {
            let removal = Removal {
                cached: true,
                ..Removal::default()
            };
            (Gix::default().remove(&place(repo), &["b.txt".into()], removal)).unwrap();
        }),
        ("staged and gone", |repo| {
            repo.write("secret.txt", "s\n");
            stage(repo, "secret.txt");
            repo.delete("secret.txt");
        }),
        ("staged", |repo| {
            repo.write("secret.txt", "s\n").write("a.txt", "s\n");
            stage(repo, "secret.txt");
            stage(repo, "a.txt");
        }),
        ("in conflict", |repo| {
            repo.conflict("ours.txt", "base\n", "ours\n", "theirs\n");
        }),
    ];
    for (name, state) in states {
        for target in ["HEAD", "side"] {
            let (_dir, repo) = forked();
            state(&repo);
            let to = Sha::new(repo.sha(target));
            (Gix::default().reset(&place(&repo), &to, ResetMode::Hard)).unwrap();
            assert_eq!(staged(&repo), [""; 0], "{name}, to {target}");
            let status = Gix::default().status(&place(&repo)).unwrap();
            assert_eq!(status.entries, [], "{name}, to {target}");
            assert!(!repo.dir().join("secret.txt").exists(), "{name}");
        }
    }
}

/// A sparse checkout of `dir` alone beside the files of the top, its flags as git sets them.
fn sparse() -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    for name in ["top.txt", "dir/one", "out/x", "out/y"] {
        repo.write(name, format!("{name}\n"));
    }
    let first = repo.commit_all("first");
    repo.branch("side", &first).head_on("side");
    repo.write("out/x", "side\n").write("out/new", "new\n");
    repo.commit_all("side");
    repo.head_on("main").write("out/x", "out/x\n");
    repo.delete("out/new");
    repo.stage_all();
    repo.config("[core]\n\tsparseCheckout = true\n\tsparseCheckoutCone = true\n");
    let info = repo.git_dir().join("info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("sparse-checkout"), "/*\n!/*/\n/dir/\n").unwrap();
    for name in ["out/x", "out/y"] {
        flag(&repo, name, true);
    }
    std::fs::remove_dir_all(repo.dir().join("out")).unwrap();
    (dir, repo)
}

/// RR22-08: a file that is not there because it is left out is not a deletion.
#[test]
fn staging_in_a_sparse_checkout_deletes_nothing_outside_it() {
    for all in [false, true] {
        let (_dir, repo) = sparse();
        repo.write("dir/one", "changed\n");
        let staging = Staging {
            add: if all { Vec::new() } else { everything() },
            all,
            ..Staging::default()
        };
        Gix::default().stage(&place(&repo), &staging).unwrap();
        assert_eq!(staged(&repo), ["Modified dir/one"], "all: {all}");
    }
}

/// As git: a path outside the checkout is named to nobody's profit.
#[test]
fn a_path_left_out_of_the_worktree_is_neither_staged_nor_removed() {
    let (_dir, repo) = sparse();
    let place = place(&repo);
    repo.write("out/mine", MINE);
    for path in ["out", "out/x", "out/mine"] {
        let staging = Staging {
            add: vec![path.into()],
            ..Staging::default()
        };
        let refused = Gix::default().stage(&place, &staging).unwrap_err();
        assert!(refused.0.contains("left out"), "{path}: {refused}");
    }
    let removal = Removal {
        recursive: true,
        force: true,
        ..Removal::default()
    };
    let refused = (Gix::default().remove(&place, &["out".into()], removal)).unwrap_err();
    assert!(refused.0.contains("left out"), "{refused}");
    let removed = (Gix::default().remove(&place, &everything(), removal)).unwrap();
    assert_eq!(removed, ["dir/one", "top.txt"]);
    assert_eq!(
        read(&repo.dir().join("out/mine")).as_deref(),
        Some(MINE),
        "what is there stays"
    );
}

/// A stash of a sparse checkout deletes nothing it leaves out, and holds a change made there.
#[test]
fn a_stash_in_a_sparse_checkout_holds_what_changed_and_no_deletion() {
    let (_dir, repo) = sparse();
    let git = Gix::default();
    assert_eq!(git.stash_push(&place(&repo), None, false).unwrap(), None);
    repo.write("dir/one", "changed\n").write("out/x", MINE);
    let stash = git.stash_push(&place(&repo), None, false).unwrap().unwrap();
    let own = git2::Repository::open(repo.dir()).unwrap();
    let tree = |revision: &str| {
        own.revparse_single(revision)
            .and_then(|at| at.peel_to_tree())
            .unwrap()
    };
    let (head, held) = (tree("HEAD"), tree(stash.as_str()));
    let diff = own
        .diff_tree_to_tree(Some(&head), Some(&held), None)
        .unwrap();
    let paths: Vec<_> = (diff.deltas())
        .map(|delta| delta.new_file().path().unwrap().to_path_buf())
        .collect();
    assert_eq!(paths, [Path::new("dir/one"), Path::new("out/x")]);
    assert!(
        !repo.dir().join("out").exists(),
        "left out again, as in git"
    );
    assert_eq!(skipped(&repo), ["out/x", "out/y"]);
    git.stash_pop(&place(&repo), 0).unwrap();
    assert_eq!(read(&repo.dir().join("out/x")).as_deref(), Some(MINE));
    assert_eq!(
        read(&repo.dir().join("dir/one")).as_deref(),
        Some("changed\n")
    );
}

/// Neither is the stash's to delete: a file where a tracked folder was, when the untracked ones are not asked for.
#[test]
fn a_stash_that_would_delete_an_untracked_file_is_refused() {
    let (dir, repo) = forked();
    std::fs::remove_dir_all(dir.path().join("dir")).unwrap();
    repo.write("dir", MINE);
    let git = Gix::default();
    let refused = git.stash_push(&place(&repo), None, false).unwrap_err();
    assert!(refused.0.contains("dir: untracked"), "{refused}");
    assert_eq!(read(&dir.path().join("dir")).as_deref(), Some(MINE));
    git.stash_push(&place(&repo), None, true).unwrap().unwrap();
    assert_eq!(
        read(&dir.path().join("dir/one")).as_deref(),
        Some("dir/one\n")
    );
    git.stash_pop(&place(&repo), 0).unwrap();
    assert_eq!(read(&dir.path().join("dir")).as_deref(), Some(MINE));
}

/// An untracked file of a stash goes over nothing, a tracked file of the same name neither.
#[test]
fn a_stash_s_untracked_file_goes_over_no_tracked_one() {
    let (dir, repo) = forked();
    repo.write("later.txt", MINE);
    let git = Gix::default();
    git.stash_push(&place(&repo), None, true).unwrap().unwrap();
    repo.write("later.txt", "committed since\n");
    repo.commit_all("later");
    let refused = git.stash_pop(&place(&repo), 0).unwrap_err();
    assert!(refused.0.contains("later.txt"), "{refused}");
    assert_eq!(
        read(&dir.path().join("later.txt")).as_deref(),
        Some("committed since\n")
    );
    assert_eq!(git.stashes(&place(&repo)).unwrap().len(), 1, "it is kept");
}

/// As git: before the first commit a new branch is only the one `HEAD` names.
#[test]
fn a_branch_is_switched_to_before_the_first_commit() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    (Gix::default().switch(&place(&repo), "fresh", SwitchTo::MadeHere)).unwrap();
    let head = std::fs::read_to_string(repo.git_dir().join("HEAD")).unwrap();
    assert_eq!(head, "ref: refs/heads/fresh\n");
}

/// As git: what the target changes outside the checkout changes in the index alone.
#[test]
fn a_switch_and_a_worktree_stay_as_sparse_as_the_checkout() {
    let (_dir, repo) = sparse();
    let git = Gix::default();
    let at = place(&repo);
    git.worktree_add(&at, &repo.dir().join("wt"), "side")
        .unwrap();
    let linked = Repo::at(&repo.dir().join("wt"));
    assert_eq!(skipped(&linked), ["out/new", "out/x", "out/y"]);
    assert!(!linked.dir().join("out").exists());
    assert_eq!(
        read(&linked.dir().join("dir/one")).as_deref(),
        Some("dir/one\n")
    );
    git.worktree_remove(&at, &repo.dir().join("wt")).unwrap();
    git.switch(&at, "side", SwitchTo::Existing).unwrap();
    assert_eq!(skipped(&repo), ["out/new", "out/x", "out/y"]);
    assert!(!repo.dir().join("out").exists());
    assert_eq!(staged(&repo), [""; 0]);
}

/// A folder made a link to one elsewhere: what is behind it is not this worktree's.
#[cfg(unix)]
#[test]
fn no_verb_writes_or_deletes_through_a_link() {
    for (name, verb) in VERBS {
        let (dir, repo) = forked();
        let away = tempfile::tempdir().unwrap();
        for file in ["one", "two"] {
            std::fs::write(away.path().join(file), MINE).unwrap();
        }
        std::fs::remove_dir_all(dir.path().join("dir")).unwrap();
        std::os::unix::fs::symlink(away.path(), dir.path().join("dir")).unwrap();
        let _ = verb(&place(&repo), &repo);
        for file in ["one", "two"] {
            assert_eq!(
                read(&away.path().join(file)).as_deref(),
                Some(MINE),
                "{name}: {file}"
            );
        }
    }
}

/// A second name of a tracked file is another's: git replaces the file, and never writes into it.
#[cfg(unix)]
#[test]
fn a_file_with_a_second_name_is_replaced_and_not_written_into() {
    let (dir, repo) = forked();
    let other = dir.path().join("other-name");
    std::fs::hard_link(dir.path().join("a.txt"), &other).unwrap();
    (Gix::default().switch(&place(&repo), "side", SwitchTo::Existing)).unwrap();
    assert_eq!(read(&dir.path().join("a.txt")).as_deref(), Some("side\n"));
    assert_eq!(read(&other).as_deref(), Some("a.txt\n"));
}

/// The index says what is staged: files brought back from a commit alone leave it as it was.
#[test]
fn files_restored_from_a_commit_are_not_staged() {
    let (dir, repo) = forked();
    let from_side = Restoring {
        source: Some(side(&repo)),
        ..Restoring::default()
    };
    (Gix::default().restore(&place(&repo), &everything(), &from_side)).unwrap();
    assert_eq!(staged(&repo), [""; 0]);
    assert_eq!(read(&dir.path().join("a.txt")).as_deref(), Some("side\n"));
    assert_eq!(read(&dir.path().join("new.txt")).as_deref(), Some("new\n"));
    assert_eq!(read(&dir.path().join("c.txt")), None, "side has none");
}

/// RR22-12: a file only announced (`git add -N`) is in no commit, and no stash would hold its text.
#[test]
fn a_file_only_announced_is_neither_recorded_nor_stashed() {
    let (dir, repo) = forked();
    repo.write("later.txt", MINE).write("dir/one", "changed\n");
    stage(&repo, "dir/one");
    stage(&repo, "later.txt");
    let own = git2::Repository::open(repo.dir()).unwrap();
    let mut index = own.index().unwrap();
    let mut entry = index.get_path(Path::new("later.txt"), 0).unwrap();
    entry.flags_extended |= git2::IndexEntryExtendedFlag::INTENT_TO_ADD.bits();
    entry.id = own.blob(b"").unwrap();
    index.add(&entry).unwrap();
    index.write().unwrap();
    let place = place(&repo);
    let refused = Gix::default().stash_push(&place, None, false).unwrap_err();
    assert!(refused.0.contains("later.txt"), "{refused}");
    assert_eq!(read(&dir.path().join("later.txt")).as_deref(), Some(MINE));
    let committed = Gix::default()
        .commit_index(&place, "x\n", &Recording::default())
        .unwrap();
    assert_eq!(committed.files, ["dir/one"]);
    let nothing = Gix::default().commit_index(&place, "again\n", &Recording::default());
    assert!(nothing.is_err(), "nothing else is staged");
    // gone from the disk, there is nothing of it to hold
    std::fs::remove_file(dir.path().join("later.txt")).unwrap();
    assert!((Gix::default().stash_push(&place, None, false).unwrap()).is_some());
    assert!(Gix::default().status(&place).unwrap().entries.is_empty());
}

/// A program the attributes name writes the file git would write: libgit2 runs none, so nothing moves.
#[test]
fn a_file_written_through_a_filter_driver_refuses_the_verb() {
    let (dir, repo) = forked();
    repo.write(".gitattributes", "a.txt filter=mask\n");
    repo.commit_all("attributes");
    // git writes a file as it is when its driver is not configured
    (Gix::default().switch(&place(&repo), "side", SwitchTo::Existing)).unwrap();
    (Gix::default().switch(&place(&repo), "main", SwitchTo::Existing)).unwrap();
    repo.config("[filter \"mask\"]\n\tsmudge = tr a-z A-Z\n");
    for (name, verb) in &VERBS[1..6] {
        let refused = verb(&place(&repo), &repo).unwrap_err();
        assert!(
            refused.0.contains("filter driver `mask`"),
            "{name}: {refused}"
        );
        assert_eq!(
            read(&dir.path().join("a.txt")).as_deref(),
            Some("a.txt\n"),
            "{name}"
        );
        assert_eq!(read(&dir.path().join("new.txt")), None, "{name}");
    }
}

/// D-37(1): every write to the worktree goes through `files`. libgit2's own checkout, stash and reset compare by
/// themselves, and delete what the verb never named.
#[test]
fn nothing_goes_round_the_door() {
    const ITS_OWN: [&str; 13] = [
        "checkout_",
        "CheckoutBuilder",
        "stash_save",
        "stash_apply",
        ".stash_pop(",
        ".reset(",
        "reset_default",
        ".merge(",
        ".cherrypick(",
        ".revert(",
        "RepoBuilder",
        ".worktree(",
        "WorktreePruneOptions",
    ];
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut seen = 0;
    let mut round = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let at = entry.unwrap().path();
        let name = at.file_name().unwrap().to_string_lossy().into_owned();
        // the door, the port's own names for its verbs, and the helpers of tests
        if at.is_dir() || ["files.rs", "lib.rs", "testing.rs"].contains(&name.as_str()) {
            continue;
        }
        seen += 1;
        for (n, line) in std::fs::read_to_string(&at).unwrap().lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for call in ITS_OWN.iter().filter(|call| code.contains(**call)) {
                round.push(format!("{name}:{}: {call}", n + 1));
            }
        }
    }
    assert!(seen > 10, "the sources were read");
    assert_eq!(round, [""; 0]);
}
