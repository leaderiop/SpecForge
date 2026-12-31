//! What `git rm` takes out of the index and off the disk, what an entry only announced is in, and what a file that is
//! converted on its way in or out is read as.

use std::path::Path;

use specforge_effects::git::{Git, GitChange, Recording, Removal, Staging};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;
use super::writes::indexed;

#[test]
fn removing_a_changed_file_needs_force_and_cached_keeps_it_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a").write("b.txt", "b");
    repo.commit_all("first");
    repo.write("a.txt", "changed");
    let place = place(&repo);
    let git = Gix::default();
    let refused = git
        .remove(&place, &["a.txt".into()], Removal::default())
        .unwrap_err();
    assert!(refused.0.contains("local modifications"), "{refused}");
    assert!(
        refused.0.contains("specforge git rm -f -- a.txt")
            && refused.0.contains("specforge git rm --cached -- a.txt"),
        "{refused}"
    );
    let cached = Removal {
        cached: true,
        ..Removal::default()
    };
    // the index still matches HEAD, so --cached loses nothing
    assert_eq!(
        git.remove(&place, &["a.txt".into()], cached).unwrap(),
        ["a.txt"]
    );
    assert!(repo.dir().join("a.txt").is_file());
    repo.write("b.txt", "changed");
    let forced = Removal {
        force: true,
        ..Removal::default()
    };
    assert_eq!(
        git.remove(&place, &["b.txt".into()], forced).unwrap(),
        ["b.txt"]
    );
    assert!(!repo.dir().join("b.txt").exists());
    assert_eq!(indexed(&repo), Vec::<String>::new());
}

#[test]
fn removing_a_conflicted_path_takes_every_stage() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("keep.txt", "k");
    repo.commit_all("first");
    repo.conflict("c.txt", "base\n", "ours\n", "theirs\n");
    let removed = Gix::default()
        .remove(&place(&repo), &["c.txt".into()], Removal::default())
        .unwrap();
    assert_eq!(removed, ["c.txt"]);
    assert_eq!(indexed(&repo), ["keep.txt"]);
}

#[cfg(unix)]
#[test]
fn removing_never_follows_a_link_out_of_the_worktree() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("x.txt"), "precious").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("d/x.txt", "x");
    repo.commit_all("first");
    std::fs::remove_dir_all(repo.dir().join("d")).unwrap();
    std::os::unix::fs::symlink(outside.path(), repo.dir().join("d")).unwrap();
    let refused = Gix::default()
        .remove(&place(&repo), &["d/x.txt".into()], Removal::default())
        .unwrap_err();
    assert!(refused.0.contains("beyond a symbolic link"), "{refused}");
    assert!(outside.path().join("x.txt").is_file());
    assert_eq!(indexed(&repo), ["d/x.txt"], "nothing changed");
}

/// RR22-12: a file only announced (`git add -N`) is in no commit, and no stash would hold its text.
#[test]
fn a_file_only_announced_is_neither_recorded_nor_stashed() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a\n");
    repo.commit_all("first");
    repo.write("later.txt", "mine\n")
        .write("a.txt", "changed\n");
    repo.stage(&["a.txt", "later.txt"]);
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
    let kept = std::fs::read_to_string(dir.path().join("later.txt")).unwrap();
    assert_eq!(kept, "mine\n");
    let committed = Gix::default()
        .commit_index(&place, "x\n", &Recording::default())
        .unwrap();
    assert_eq!(committed.files, ["a.txt"]);
    let nothing = Gix::default().commit_index(&place, "again\n", &Recording::default());
    assert!(nothing.is_err(), "nothing else is staged");
    // gone from the disk, there is nothing of it to hold
    std::fs::remove_file(dir.path().join("later.txt")).unwrap();
    assert!((Gix::default().stash_push(&place, None, false).unwrap()).is_some());
    assert!(Gix::default().status(&place).unwrap().entries.is_empty());
}

/// `core.safecrlf` keeps git from recording line ends that would not come back, never from reading a status.
#[test]
fn a_status_reads_line_ends_that_would_not_be_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a\n").write("b.txt", "b\n");
    repo.commit_all("first");
    repo.config("[core]\n\tautocrlf = true\n\tsafecrlf = true");
    repo.write("a.txt", "one\r\ntwo\n");
    let place = place(&repo);
    let status = Gix::default().status(&place).unwrap();
    let changed: Vec<_> = (status.entries.iter())
        .map(|entry| (entry.path.as_str(), entry.worktree))
        .collect();
    assert_eq!(changed, [("a.txt", Some(GitChange::Modified))]);
    let add = Staging {
        add: vec!["a.txt".into()],
        ..Staging::default()
    };
    let refused = Gix::default().stage(&place, &add).unwrap_err();
    assert!(refused.0.contains("CRLF"), "{refused}");
}

/// A clean filter keeps a text out of the repository. No verb runs one, so none records what the disk holds.
#[test]
fn a_text_a_filter_driver_keeps_out_is_never_stored() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write(".gitattributes", "key.txt filter=mask\n")
        .write("key.txt", "MASK\n")
        .write("b.txt", "b\n");
    repo.commit_all("first");
    repo.config("[filter \"mask\"]\n\tclean = sed s/secret/MASK/\n\tsmudge = sed s/MASK/secret/");
    repo.write("key.txt", "secret\n").write("b.txt", "mine\n");
    let place = place(&repo);
    let git = Gix::default();
    let all = Staging {
        all: true,
        ..Staging::default()
    };
    let named = Staging {
        add: vec!["key.txt".into()],
        ..Staging::default()
    };
    let refusals = [
        git.stage(&place, &all).unwrap_err(),
        git.stage(&place, &named).unwrap_err(),
        git.stash_push(&place, None, false).unwrap_err(),
        git.stash_push(&place, None, true).unwrap_err(),
    ];
    for refused in refusals {
        assert!(refused.0.contains("filter driver `mask`"), "{refused}");
    }
    let own = git2::Repository::open(repo.dir()).unwrap();
    let raw = git2::Oid::hash_object(git2::ObjectType::Blob, b"secret\n").unwrap();
    assert!(own.find_blob(raw).is_err(), "the raw text is an object");
    let kept = std::fs::read_to_string(dir.path().join("key.txt")).unwrap();
    assert_eq!(kept, "secret\n");
}
