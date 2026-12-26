//! `git commit -- <paths>` in a sparse checkout, as git: what counts is whether the entry says that no file is there, never
//! whether the checkout would keep one there. Every repository here is a throwaway one.

use std::path::Path;

use specforge_effects::git::Recording;
use specforge_git::testing::Repo;

use super::door::{MINE, flag, forked, sparse};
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
