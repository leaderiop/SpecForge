//! `git commit -- <paths>` in a sparse checkout, as git: what counts is whether the entry says that no file is there, never
//! whether the checkout would keep one there; and what `git add` takes of a repository of its own there. Every repository
//! here is a throwaway one.

use std::path::Path;

use specforge_effects::git::{Git, Recording, Removal, Staging};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{MINE, flag, forked, sparse, staged};
use super::place;
use super::writes::commit_only;

/// `paths` committed, and what the commit has at each of `asked`.
fn committed<const N: usize>(repo: &Repo, paths: &[&str], asked: [&str; N]) -> [Option<String>; N] {
    let paths: Vec<String> = paths.iter().map(|path| (*path).into()).collect();
    commit_only(&place(repo), "m\n", &paths, &Recording::default()).unwrap();
    let own = git2::Repository::open(repo.dir()).unwrap();
    let tree = own.head().unwrap().peel_to_tree().unwrap();
    asked.map(|path| {
        let blob = own.find_blob(tree.get_path(Path::new(path)).ok()?.id());
        Some(String::from_utf8(blob.unwrap().content().to_vec()).unwrap())
    })
}

/// The flag of `path` off, as `git status` writes the index once the file is back.
fn looked_at(repo: &Repo, path: &str) {
    let own = git2::Repository::open(repo.dir()).unwrap();
    let mut index = own.index().unwrap();
    let mut entry = index.get_path(Path::new(path), 0).unwrap();
    entry.flags_extended &= !git2::IndexEntryExtendedFlag::SKIP_WORKTREE.bits();
    index.add(&entry).unwrap();
    index.write().unwrap();
}

/// RR24-05: a file put back and changed is committed as any other, its flag still on or taken off since; one that is not
/// there keeps its entry.
#[test]
fn a_file_put_back_outside_the_checkout_is_committed() {
    for looked in [false, true] {
        for paths in [&["out/x"][..], &["out"], &["out/x", "dir/one"], &["*"]] {
            let (_dir, repo) = sparse();
            repo.write("out/x", MINE).write("dir/one", MINE);
            if looked {
                looked_at(&repo, "out/x");
            }
            let [x, y, one] = committed(&repo, paths, ["out/x", "out/y", "dir/one"]);
            let named = paths.len() == 2 || paths == ["*"];
            let one_has = if named { MINE } else { "dir/one\n" };
            assert_eq!(x.as_deref(), Some(MINE), "{paths:?}, {looked}");
            assert_eq!(y.as_deref(), Some("out/y\n"), "{paths:?}, {looked}");
            assert_eq!(one.as_deref(), Some(one_has), "{paths:?}, {looked}");
        }
    }
}

/// Put back, seen by `git status`, then deleted by the person: that is a deletion, and it is committed.
#[test]
fn a_file_put_back_then_deleted_is_committed_as_deleted() {
    for paths in [&["out/x"][..], &["out/x", "dir/one"], &["*"]] {
        let (_dir, repo) = sparse();
        repo.write("dir/one", MINE);
        looked_at(&repo, "out/x");
        let [x, y] = committed(&repo, paths, ["out/x", "out/y"]);
        assert_eq!(x, None, "{paths:?}");
        assert_eq!(y.as_deref(), Some("out/y\n"), "{paths:?}");
    }
}

/// A flag somebody set by hand keeps the file out, there or not: with no sparse checkout, and in one that says it expects
/// files outside its patterns.
#[test]
fn a_file_flagged_by_hand_stays_out_of_the_commit() {
    let (_dir, repo) = forked();
    flag(&repo, "a.txt", true);
    flag(&repo, "c.txt", true);
    repo.write("a.txt", MINE)
        .write("b.txt", MINE)
        .delete("c.txt");
    let [a, b, c] = committed(&repo, &["*"], ["a.txt", "b.txt", "c.txt"]);
    assert_eq!(a.as_deref(), Some("a.txt\n"));
    assert_eq!(b.as_deref(), Some(MINE));
    assert_eq!(c.as_deref(), Some("c.txt\n"));
    let (_dir, repo) = sparse();
    repo.config("[sparse]\n\texpectFilesOutsideOfPatterns = true\n");
    repo.write("out/x", MINE).write("dir/one", MINE);
    let [x, one] = committed(&repo, &["*"], ["out/x", "dir/one"]);
    assert_eq!(x.as_deref(), Some("out/x\n"));
    assert_eq!(one.as_deref(), Some(MINE));
}

/// As git: a new repository of its own is a folder to the checkout's patterns, and one the index holds is a file, which
/// `/*` keeps. Outside, nothing is staged, by its name or with everything; inside, the commit it is at is.
#[test]
fn a_new_repository_outside_the_checkout_is_not_staged() {
    for (at, kept) in [("repo", false), ("out/repo", false), ("dir/repo", true)] {
        for asked in ["*", at, &format!("{at}/")] {
            let (_dir, repo) = sparse();
            let inner = Repo::init(&repo.dir().join(at));
            inner.write("f.txt", "f\n").commit_all("inner");
            let staging = Staging {
                add: vec![asked.into()],
                ..Staging::default()
            };
            let stage = || Gix::default().stage(&place(&repo), &staging);
            let answer = stage();
            if kept {
                answer.unwrap();
                assert_eq!(staged(&repo), [format!("Added {at}")], "{asked}");
                continue;
            }
            let refused = answer.expect_err(asked);
            assert!(refused.0.contains("left out"), "{asked}: {refused}");
            assert_eq!(staged(&repo), [""; 0], "{asked}");
            if at == "repo" {
                let own = git2::Repository::open(repo.dir()).unwrap();
                let mut held = own.index().unwrap();
                held.add_path(Path::new(at)).unwrap();
                held.write().unwrap();
                let next = inner.write("f.txt", "g\n").commit_all("again");
                stage().unwrap();
                held.read(true).unwrap();
                let entry = held.get_path(Path::new(at), 0).unwrap();
                assert_eq!(entry.id.to_string(), next, "{asked}");
            }
        }
    }
}

/// As git: a repository in conflict is held by the index, and is no new one. Its resolution is staged, and it is taken out.
#[test]
fn a_repository_in_conflict_is_resolved_whatever_the_checkout_says_of_folders() {
    let (_dir, repo) = sparse();
    let inner = Repo::init(&repo.dir().join("repo"));
    let next = inner.write("f.txt", "f\n").commit_all("inner");
    let own = git2::Repository::open(repo.dir()).unwrap();
    let conflict = || {
        let mut index = own.index().unwrap();
        index.add_path(Path::new("repo")).unwrap();
        let mut entry = index.get_path(Path::new("repo"), 0).unwrap();
        index.remove_path(Path::new("repo")).unwrap();
        for stage in 1..=3 {
            entry.flags = entry.flags & 0xfff | stage << 12;
            index.add(&entry).unwrap();
        }
        assert!(index.has_conflicts());
        index.write().unwrap();
    };
    let held = |stage| {
        let mut index = own.index().unwrap();
        index.read(true).unwrap();
        let entry = index.get_path(Path::new("repo"), stage);
        entry.map(|entry| entry.id.to_string())
    };
    let (place, git) = (place(&repo), Gix::default());
    for (add, all) in [
        (&["repo"][..], false),
        (&["repo/"], false),
        (&["*"], false),
        (&[], true),
    ] {
        conflict();
        let staging = Staging {
            add: add.iter().map(|path| (*path).into()).collect(),
            all,
            ..Staging::default()
        };
        git.stage(&place, &staging).unwrap();
        assert_eq!((held(0), held(2)), (Some(next.clone()), None), "{add:?}");
    }
    for named in ["repo", "*"] {
        conflict();
        let cached = Removal {
            cached: true,
            recursive: true,
            force: true,
            ..Removal::default()
        };
        git.remove(&place, &[named.into()], cached).unwrap();
        assert_eq!((held(0), held(2)), (None, None), "{named}");
        repo.stage_all();
    }
}

/// As git, which asks its patterns about a new repository as `repo/`: a file of no name in it, and then the folder.
#[test]
fn a_pattern_that_keeps_what_is_in_a_repository_keeps_it() {
    for (patterns, kept) in [
        ("/*\n!/*/\n/repo/*\n", true),
        ("/*\n!/*/\n/repo/**\n", true),
        ("*\n!repo/\n", true),
        ("*\n!repo\n", true),
        ("/*\n!/repo/\n", false),
        ("/dir/\n", false),
    ] {
        let (_dir, repo) = sparse();
        std::fs::write(repo.git_dir().join("info/sparse-checkout"), patterns).unwrap();
        let inner = Repo::init(&repo.dir().join("repo"));
        inner.write("f.txt", "f\n").commit_all("inner");
        let staging = Staging {
            add: vec!["repo".into()],
            ..Staging::default()
        };
        let answer = Gix::default().stage(&place(&repo), &staging);
        assert_eq!(answer.is_ok(), kept, "{patterns:?}: {answer:?}");
    }
}
