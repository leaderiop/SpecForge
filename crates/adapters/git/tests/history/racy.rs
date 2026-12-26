//! git's racy-clean rule across an index write: a file changed in the second its entry was staged keeps its stat (size,
//! seconds), so only the index's own timestamp tells a reader to compare its content. An index written in a later
//! second must smudge such an entry (size 0), as git does, or every reader sees the file unchanged. That holds for the
//! index libgit2 writes itself (a checkout, a reset, a merge) as for the one staging writes.

use std::fs::File;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use specforge_effects::git::{
    Git, GitChange, Merging, Picking, Removal, ResetMode, Restoring, Sha, Staging, SwitchTo,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;

/// A second long past, so every write below lands after it.
fn second() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

/// `rel`'s (a file under `repo`, or the index when `None`) modification time set to `nanos` into [`second`].
fn stamp(repo: &Repo, rel: Option<&str>, nanos: u64) {
    let path = rel.map_or_else(|| repo.git_dir().join("index"), |rel| repo.dir().join(rel));
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(second() + Duration::from_nanos(nanos))
        .unwrap();
}

/// `a.txt` staged at 100 ns into [`second`], the index written at 500 ns, then `a.txt` rewritten to the same size at
/// 900 ns: its stat matches its entry's to the second, and only the index's timestamp makes it racy. `c.txt` is
/// tracked, `b.txt` new.
fn raced() -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    // ctime cannot be set: left out of the stat, it cannot tell the rewrite either
    repo.config("[core]\n\ttrustctime = false");
    repo.write("a.txt", "k\n").write("c.txt", "c\n");
    stamp(&repo, Some("a.txt"), 100);
    repo.commit_all("first");
    stamp(&repo, None, 500);
    repo.write("a.txt", "l\n").write("b.txt", "b\n");
    stamp(&repo, Some("a.txt"), 900);
    (dir, repo)
}

/// The worktree change the status reads for `path`.
fn worktree_change(repo: &Repo, path: &str) -> Option<GitChange> {
    let status = Gix::default().status(&place(repo)).unwrap();
    status
        .entries
        .into_iter()
        .find(|e| e.path == path)
        .and_then(|e| e.worktree)
}

#[test]
fn staging_another_file_keeps_a_racy_rewrite_seen() {
    let (_dir, repo) = raced();
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
    let staging = Staging {
        add: vec!["b.txt".into()],
        ..Staging::default()
    };
    Gix::default().stage(&place(&repo), &staging).unwrap();
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}

#[test]
fn removing_another_file_keeps_a_racy_rewrite_seen() {
    let (_dir, repo) = raced();
    let removal = Removal {
        cached: true,
        ..Removal::default()
    };
    Gix::default()
        .remove(&place(&repo), &["c.txt".into()], removal)
        .unwrap();
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}

#[test]
fn an_unchanged_racy_entry_is_not_smudged() {
    let (_dir, repo) = raced();
    repo.write("a.txt", "k\n");
    stamp(&repo, Some("a.txt"), 100);
    let staging = Staging {
        add: vec!["b.txt".into()],
        ..Staging::default()
    };
    Gix::default().stage(&place(&repo), &staging).unwrap();
    let index = repo.open().index().unwrap();
    let entry = index.entry_by_path("a.txt".into()).unwrap();
    assert_eq!(entry.stat.size, 2, "only a changed file is smudged");
    assert_eq!(worktree_change(&repo, "a.txt"), None);
}

/// `HEAD`'s commit with `d.txt` added, on the branch `side`; the worktree and the index are left as they are.
pub(super) fn side(repo: &Repo) -> String {
    beside(repo, "side", "d.txt", "d\n")
}

/// `HEAD`'s commit with `text` at `path`, on the branch `branch`; the worktree and the index are left as they are.
fn beside(repo: &Repo, branch: &str, path: &str, text: &str) -> String {
    let git = repo.open();
    let head = git.head_commit().unwrap();
    let blob = git.write_blob(text).unwrap().detach();
    let mut tree = git.edit_tree(head.tree_id().unwrap()).unwrap();
    tree.upsert(path, gix::objs::tree::EntryKind::Blob, blob)
        .unwrap();
    let tree = tree.write().unwrap().detach();
    let who = gix::actor::SignatureRef {
        name: "Test".into(),
        email: "test@example.com".into(),
        time: "1700000100 +0000",
    };
    let branch = format!("refs/heads/{branch}");
    git.commit_as(who, who, branch.as_str(), "side\n", tree, [head.id])
        .unwrap()
        .to_string()
}

/// `a.txt` as it was staged, and as its attributes write it.
const WAS: &str = "one\r\ntwo\nend\r\n";
const BACK: &str = "one\r\ntwo\r\nend\r\n";

/// How `a.txt` was edited, and whether git calls that a change.
const EDITS: [(&str, &str, bool); 4] = [
    ("its ends, to another size", "one\ntwo\nend\n", true),
    ("its ends, to the same size", "one\ntwo\r\nend\r\n", false),
    ("its text, to the same size", "onf\r\ntwo\nend\r\n", true),
    ("its text, to another size", "one more\r\n", true),
];

/// When, in nanoseconds into [`second`]: the file's time, then the index's. The entry was read at 0.
const TIMES: [(&str, u64, u64); 4] = [
    ("in the instant of the index", 0, 0),
    ("in the second of the index", 0, 500),
    ("later than an index as old", 5_000_000_000, 500),
    ("before the index", 5_000_000_000, 10_000_000_000),
];

/// `a.txt`, written with CRLF by its attributes, then edited to `text` at a time of [`TIMES`]; `side` changes it, and
/// `other` adds a file. `o.txt` is new.
fn edited(text: &str, file: u64, index: u64) -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.config("[core]\n\ttrustctime = false");
    repo.write(".gitattributes", "*.txt text eol=crlf\n")
        .write("a.txt", WAS);
    stamp(&repo, Some("a.txt"), 0);
    let staging = Staging {
        add: vec!["*".into()],
        ..Staging::default()
    };
    Gix::default().stage(&place(&repo), &staging).unwrap();
    repo.commit("first");
    beside(&repo, "side", "a.txt", "side\n");
    beside(&repo, "other", "n.txt", "n\n");
    repo.write("a.txt", text).write("o.txt", "o\r\n");
    stamp(&repo, Some("a.txt"), file);
    stamp(&repo, None, index);
    (dir, repo)
}

/// A file of another size than its entry's has changed, whatever its text, and in whatever second: git reads the text of
/// none but one whose size and time are the entry's, and smudges no other.
#[test]
fn an_edit_is_told_the_same_in_the_second_of_the_index_and_after_it() {
    let git = Gix::default();
    let mut wrong = Vec::new();
    for (how, text, changes) in EDITS {
        for (when, file, index) in TIMES {
            let made = || edited(text, file, index);
            let reads = |repo: &Repo| std::fs::read_to_string(repo.dir().join("a.txt")).ok();
            let mut is = |verb: &str, right: bool| {
                if !right {
                    wrong.push(format!("{verb}: {how}, {when}"));
                }
            };
            let seen = |repo: &Repo| (worktree_change(repo, "a.txt").is_some()) == changes;

            // the edit stays, and is still told once the index is written again
            let (_dir, repo) = made();
            is("status", seen(&repo));
            let staging = Staging {
                add: vec!["o.txt".into()],
                ..Staging::default()
            };
            git.stage(&place(&repo), &staging).unwrap();
            is("add of another", seen(&repo));
            let kept = repo.open().index().unwrap();
            let smudged = kept.entry_by_path("a.txt".into()).unwrap().stat.size == 0;
            let hidden = changes && text.len() == WAS.len() && file == 0;
            is("the size kept", smudged == hidden);
            let (_dir, repo) = made();
            let head = Sha::new(repo.sha("HEAD"));
            (git.reset(&place(&repo), &head, "HEAD", ResetMode::Mixed)).unwrap();
            is("reset", seen(&repo));
            let (_dir, repo) = made();
            (git.switch(&place(&repo), "other", SwitchTo::Existing)).unwrap();
            is(
                "switch",
                seen(&repo) && reads(&repo).as_deref() == Some(text),
            );

            // the file is put back
            let from = Restoring {
                source: Some(head),
                ..Restoring::default()
            };
            for (verb, restoring) in [("restore", Restoring::default()), ("restore -s", from)] {
                let (_dir, repo) = made();
                (git.restore(&place(&repo), &["a.txt".into()], &restoring)).unwrap();
                is(verb, !changes || reads(&repo).as_deref() == Some(BACK));
            }
            let (_dir, repo) = made();
            let stash = git.stash_push(&place(&repo), None, false).unwrap();
            let back = if changes { BACK } else { text };
            is(
                "stash push",
                stash.is_some() == changes && reads(&repo).as_deref() == Some(back),
            );

            // an edit that would be lost refuses
            let (_dir, repo) = made();
            let switched = git.switch(&place(&repo), "side", SwitchTo::Existing);
            let after = if changes { text } else { "side\r\n" };
            is(
                "switch over it",
                switched.is_err() == changes && reads(&repo).as_deref() == Some(after),
            );
            let (_dir, repo) = made();
            let removed = git.remove(&place(&repo), &["a.txt".into()], Removal::default());
            is(
                "rm",
                removed.is_err() == changes && reads(&repo).is_some() == changes,
            );
        }
    }
    assert!(wrong.is_empty(), "not as git:\n{}", wrong.join("\n"));
}

#[test]
fn a_mixed_reset_keeps_a_racy_rewrite_seen() {
    let (_dir, repo) = raced();
    let head = Sha::new(repo.sha("HEAD"));
    Gix::default()
        .reset(&place(&repo), &head, "side", ResetMode::Mixed)
        .unwrap();
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}

#[test]
fn a_switch_keeps_a_racy_rewrite_seen() {
    let (_dir, repo) = raced();
    side(&repo);
    Gix::default()
        .switch(&place(&repo), "side", SwitchTo::Existing)
        .unwrap();
    assert!(repo.dir().join("d.txt").exists(), "the checkout ran");
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}

#[test]
fn a_fast_forward_merge_keeps_a_racy_rewrite_seen() {
    let (_dir, repo) = raced();
    let side = side(&repo);
    let merging = Merging {
        message: "m\n".into(),
        ..Merging::default()
    };
    let merged = Gix::default()
        .merge(&place(&repo), &Sha::new(side), &merging)
        .unwrap();
    assert!(merged.fast_forward);
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}

#[test]
fn restoring_another_file_keeps_a_racy_rewrite_seen() {
    let (_dir, repo) = raced();
    repo.write("c.txt", "changed\n");
    let restoring = Restoring {
        worktree: true,
        ..Restoring::default()
    };
    Gix::default()
        .restore(&place(&repo), &["c.txt".into()], &restoring)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.dir().join("c.txt")).unwrap(),
        "c\n"
    );
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}

#[test]
fn a_hard_reset_over_a_racy_rewrite_leaves_the_commit_and_reads_clean() {
    let (_dir, repo) = raced();
    let head = Sha::new(repo.sha("HEAD"));
    Gix::default()
        .reset(&place(&repo), &head, "side", ResetMode::Hard)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.dir().join("a.txt")).unwrap(),
        "k\n"
    );
    assert_eq!(worktree_change(&repo, "a.txt"), None);
    assert!(repo.dir().join("b.txt").exists(), "an untracked file stays");
}

/// `main` moved past the commit `side` forks from: `side` (from the first commit) adds `d.txt` and sets `c.txt` to
/// `theirs`; `main`'s second commit adds `e.txt` and sets `c.txt` to `ours`. Then `a.txt` is raced as in [`raced`]:
/// staged at 100 ns, the index written at 500 ns, rewritten to the same size at 900 ns. `side`'s sha.
fn forked(theirs: &str, ours: &str) -> (tempfile::TempDir, Repo, String) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.config("[core]\n\ttrustctime = false");
    repo.write("a.txt", "k\n").write("c.txt", "c\n");
    stamp(&repo, Some("a.txt"), 100);
    repo.commit_all("first");
    let git = repo.open();
    let head = git.head_commit().unwrap();
    let mut tree = git.edit_tree(head.tree_id().unwrap()).unwrap();
    for (path, text) in [("d.txt", "d\n"), ("c.txt", theirs)] {
        let blob = git.write_blob(text).unwrap().detach();
        tree.upsert(path, gix::objs::tree::EntryKind::Blob, blob)
            .unwrap();
    }
    let tree = tree.write().unwrap().detach();
    let who = gix::actor::SignatureRef {
        name: "Test".into(),
        email: "test@example.com".into(),
        time: "1700000100 +0000",
    };
    let side = git
        .commit_as(who, who, "refs/heads/side", "side\n", tree, [head.id])
        .unwrap()
        .to_string();
    repo.write("c.txt", ours).write("e.txt", "e\n");
    repo.commit_all("second");
    stamp(&repo, None, 500);
    repo.write("a.txt", "l\n");
    stamp(&repo, Some("a.txt"), 900);
    (dir, repo, side)
}

#[test]
fn a_three_way_merge_keeps_a_racy_rewrite_seen() {
    let (_dir, repo, side) = forked("c\n", "m\n");
    let merging = Merging {
        message: "merge side\n".into(),
        ..Merging::default()
    };
    let merged = Gix::default()
        .merge(&place(&repo), &Sha::new(side), &merging)
        .unwrap();
    assert!(!merged.fast_forward && merged.sha.is_some() && merged.conflicts.is_empty());
    assert!(repo.dir().join("d.txt").exists(), "the merge ran");
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}

/// An up-to-date merge writes nothing: the index keeps its bytes and its time.
#[test]
fn an_up_to_date_merge_leaves_the_index_as_it_was() {
    let (_dir, repo) = raced();
    let index = repo.git_dir().join("index");
    let (bytes, time) = (
        std::fs::read(&index).unwrap(),
        std::fs::metadata(&index).unwrap().modified().unwrap(),
    );
    let merging = Merging {
        message: "m\n".into(),
        ..Merging::default()
    };
    Gix::default()
        .merge(&place(&repo), &Sha::new(repo.sha("HEAD")), &merging)
        .unwrap();
    assert_eq!(std::fs::read(&index).unwrap(), bytes);
    assert_eq!(std::fs::metadata(&index).unwrap().modified().unwrap(), time);
    assert_eq!(time, second() + Duration::from_nanos(500));
}

#[test]
fn a_stash_takes_a_racy_rewrite_and_its_pop_brings_it_back_seen() {
    let (_dir, repo) = raced();
    Gix::default()
        .stash_push(&place(&repo), Some("wip"), false)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.dir().join("a.txt")).unwrap(),
        "k\n",
        "the racy rewrite was stashed"
    );
    assert_eq!(worktree_change(&repo, "a.txt"), None);
    Gix::default().stash_pop(&place(&repo), 0).unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.dir().join("a.txt")).unwrap(),
        "l\n"
    );
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}

#[test]
fn a_pick_recorded_or_staged_keeps_a_racy_rewrite_seen() {
    for picking in [Picking::Recorded, Picking::Applied, Picking::Staged] {
        let (_dir, repo, side) = forked("c\n", "m\n");
        let picked = Gix::default()
            .pick(&place(&repo), &Sha::new(side), false, picking)
            .unwrap();
        assert!(picked.conflicts.is_empty(), "{picked:?}");
        assert!(repo.dir().join("d.txt").exists(), "the pick ran");
        assert_eq!(
            worktree_change(&repo, "a.txt"),
            Some(GitChange::Modified),
            "{picking:?}"
        );
    }
}

#[test]
fn an_aborted_pick_keeps_a_racy_rewrite_seen() {
    let (_dir, repo, side) = forked("s\n", "m\n");
    let picked = Gix::default()
        .pick(&place(&repo), &Sha::new(side), false, Picking::Recorded)
        .unwrap();
    assert!(!picked.conflicts.is_empty(), "c.txt conflicts: {picked:?}");
    assert!(Gix::default().pick_end(&place(&repo), true).unwrap());
    assert_eq!(
        std::fs::read_to_string(repo.dir().join("c.txt")).unwrap(),
        "m\n"
    );
    assert_eq!(worktree_change(&repo, "a.txt"), Some(GitChange::Modified));
}
