//! A fix-up that fails once its operation landed is said, and the operation's index is put in place all the same.

#![allow(clippy::unwrap_used, reason = "a test's unwrap is its assertion")]

use std::fs::File;
use std::time::{Duration, UNIX_EPOCH};

use specforge_effects::git::Located;

use crate::held::Held;
use crate::testing::Repo;

/// `rel` (the index when `None`) stamped `nanos` into one fixed second.
fn stamp(repo: &Repo, rel: Option<&str>, nanos: u64) {
    let path = rel.map_or_else(|| repo.git_dir().join("index"), |rel| repo.dir().join(rel));
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000) + Duration::from_nanos(nanos))
        .unwrap();
}

/// The index of `repo`, whose `a.txt` was rewritten with `text` in the second it was staged, held, and written by
/// libgit2 itself with `b.txt` in it.
fn written(repo: &Repo, text: &str) -> Held {
    repo.config("[core]\n\ttrustctime = false");
    repo.write("a.txt", "k\n");
    stamp(repo, Some("a.txt"), 100);
    repo.commit_all("first");
    stamp(repo, None, 500);
    repo.write("a.txt", text).write("b.txt", "b\n");
    stamp(repo, Some("a.txt"), 900);
    let Located::Repo(place) = crate::locate::locate(repo.dir()) else {
        panic!("a repository");
    };
    let held = Held::of(&place, "stage").unwrap();
    let mut index = held.repo.index().unwrap();
    index.add_path(std::path::Path::new("b.txt")).unwrap();
    index.write().unwrap();
    held
}

#[test]
fn a_fix_up_that_fails_after_its_operation_is_said_and_the_index_put_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    let held = written(&repo, "l\n");
    let unkept = held
        .install_with(|_| Err(git2::Error::from_str("the disk is full")))
        .unwrap()
        .unwrap();
    assert!(
        unkept.starts_with("the operation completed") && unkept.contains("the disk is full"),
        "{unkept}"
    );
    let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
    assert_eq!(index.len(), 2, "what the operation wrote");
    assert!(!repo.git_dir().join("index.lock").exists());
    // a fix-up that writes answers nothing to say, and smudges the entry
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    let said = written(&repo, "l\n").install_with(|index| index.write());
    assert_eq!(said.unwrap(), None);
    let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
    let entry = index.get_path(std::path::Path::new("a.txt"), 0).unwrap();
    assert_eq!(entry.file_size, 0);
}

/// The fix-up only compares: a racy entry whose file was rewritten with the same text needs no smudge, so its stamp and
/// the index the operation wrote stay as they were. libgit2 2.0 restamps such an entry and writes the index again when a
/// comparison is not told to leave it.
#[test]
fn comparing_the_racy_entries_writes_no_index() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    let held = written(&repo, "k\n");
    let landed = std::fs::read(repo.git_dir().join("index.lock.d/index")).unwrap();
    let said = held
        .install_with(|_| panic!("no entry differs from its file"))
        .unwrap();
    assert_eq!(said, None);
    assert_eq!(std::fs::read(repo.git_dir().join("index")).unwrap(), landed);
}
