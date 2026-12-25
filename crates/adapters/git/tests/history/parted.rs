//! A file on one side where the other has a folder: a conflict to resolve, as git leaves it (D-38(2)). The file takes a
//! name of its own beside the folder, `<path>~<side>`, on the disk and in the index.

use specforge_effects::git::{Git, Merging, Picking, ResetMode, Sha};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{MINE, commit, read, stage};
use super::place;

/// `side` and `main` from one commit, each with the file `n` or the folder `n/`; `base` when the commit has the file, and
/// `more` a name the file's side adds.
fn parted(
    base: bool,
    more: Option<&str>,
    theirs: (&str, &str),
    ours: (&str, &str),
) -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a\n");
    if base {
        repo.write("n", "base\n");
    }
    let first = repo.commit_all("first");
    let holds = |branch: &str, (path, text): (&str, &str)| {
        if base {
            repo.delete("n");
        }
        repo.write(path, text);
        if let Some(more) = more.filter(|_| path == "n") {
            repo.write(more, "more\n");
        }
        repo.commit_all(branch)
    };
    let side = holds("side work", theirs);
    repo.branch("side", &side);
    std::fs::remove_dir_all(dir.path().join("n"))
        .or_else(|_| std::fs::remove_file(dir.path().join("n")))
        .unwrap();
    if let Some(more) = more {
        let _ = std::fs::remove_file(dir.path().join(more));
    }
    repo.set_ref("refs/heads/main", &first);
    if base {
        repo.write("n", "base\n");
    }
    repo.stage_all();
    holds("ours", ours);
    (dir, repo)
}

/// The conflicts of the index, `<path> <stages>`.
fn conflicts(repo: &Repo) -> Vec<String> {
    let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
    let mut out: Vec<String> = Vec::new();
    for entry in index.iter().filter(|entry| entry.flags & 0x3000 != 0) {
        let path = String::from_utf8(entry.path).unwrap();
        let stage = (entry.flags >> 12) & 3;
        match out.last_mut().filter(|last| last.starts_with(&path)) {
            Some(last) => last.push_str(&stage.to_string()),
            None => out.push(format!("{path} {stage}")),
        }
    }
    out
}

fn merge_side(repo: &Repo) -> Vec<String> {
    let merging = Merging {
        message: "merged\n".into(),
        name: "side".into(),
        ..Merging::default()
    };
    let theirs = Sha::new(repo.sha("side"));
    let merged = (Gix::default().merge(&place(repo), &theirs, &merging)).unwrap();
    (merged.conflicts.into_iter())
        .map(|c| format!("{} {}", c.path, c.kind))
        .collect()
}

const FILE: (&str, &str) = ("n", "a file\n");
const FOLDER: (&str, &str) = ("n/in", "in a folder\n");

/// RR23-05: a merge, a pick, a revert and a stash, each side with the file or with the folder.
#[test]
fn a_file_where_the_other_side_has_a_folder_goes_beside_it() {
    for base in [false, true] {
        for ours_is_file in [false, true] {
            let (theirs, ours) = match ours_is_file {
                true => (FOLDER, FILE),
                false => (FILE, FOLDER),
            };
            let (dir, repo) = parted(base, None, theirs, ours);
            let (name, by, side) = match ours_is_file {
                true => ("n~HEAD", "us", "2"),
                false => ("n~side", "them", "3"),
            };
            let kind = match (base, ours_is_file) {
                (false, _) => format!("added_by_{by}"),
                (true, true) => "deleted_by_them".into(),
                (true, false) => "deleted_by_us".into(),
            };
            let held = format!("{name} {}{side}", if base { "1" } else { "" });
            assert_eq!(merge_side(&repo), [format!("{name} {kind}")]);
            assert_eq!(conflicts(&repo), [held.as_str()]);
            assert_eq!(read(&dir.path().join(name)).as_deref(), Some("a file\n"));
            assert_eq!(
                read(&dir.path().join("n/in")).as_deref(),
                Some("in a folder\n")
            );
            // every way out: put back, and resolved
            let head = Sha::new(repo.sha("HEAD"));
            (Gix::default().reset(&place(&repo), &head, "HEAD", ResetMode::Hard)).unwrap();
            assert!(!dir.path().join(name).exists());
            assert_eq!(read(&dir.path().join(ours.0)).as_deref(), Some(ours.1));
            let status = Gix::default().status(&place(&repo)).unwrap();
            assert_eq!(status.entries, []);
            merge_side(&repo);
            stage(&repo, name);
            commit(&repo);
            assert_eq!(conflicts(&repo), [""; 0]);
            let tree = format!("HEAD:{name}");
            assert!(!repo.sha(&tree).is_empty() && !repo.sha("HEAD:n/in").is_empty());
        }
    }
}

#[test]
fn a_pick_and_a_revert_name_the_file_after_the_commit() {
    let git = Gix::default();
    let (dir, repo) = parted(false, None, FILE, FOLDER);
    let (side, head) = (Sha::new(repo.sha("side")), Sha::new(repo.sha("HEAD")));
    let name = format!("n~{} (side work)", side.short());
    let picked = (git.pick(&place(&repo), &side, false, Picking::Recorded)).unwrap();
    assert_eq!(picked.conflicts[0].path, name);
    assert_eq!(read(&dir.path().join(&name)).as_deref(), Some("a file\n"));
    git.pick_end(&place(&repo), true).unwrap();
    assert!(!dir.path().join(&name).exists());
    let status = git.status(&place(&repo)).unwrap();
    assert_eq!(status.entries, []);
    assert_eq!(repo.sha("HEAD"), head.as_str());
    // a commit that deleted the file, undone where a folder has its place
    let (dir, repo) = parted(true, None, FILE, FOLDER);
    repo.delete("n/in");
    let _ = std::fs::remove_dir(dir.path().join("n"));
    repo.write("n", "back\n");
    repo.commit_all("a file again");
    repo.delete("n");
    let gone = Sha::new(repo.commit_all("drop n"));
    repo.write("n/in", "in a folder\n");
    repo.commit_all("a folder again");
    let undone = (git.pick(&place(&repo), &gone, true, Picking::Recorded)).unwrap();
    let name = format!("n~parent of {} (drop n)", gone.short());
    assert_eq!(undone.conflicts[0].path, name);
    assert_eq!(read(&dir.path().join(&name)).as_deref(), Some("back\n"));
}

#[test]
fn a_stash_brings_its_file_back_beside_the_folder() {
    let git = Gix::default();
    for stashed in [FILE, FOLDER] {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::init(dir.path());
        repo.write("a.txt", "a\n");
        repo.commit_all("first");
        repo.write(stashed.0, stashed.1);
        stage(&repo, stashed.0);
        git.stash_push(&place(&repo), None, false).unwrap().unwrap();
        let now = if stashed == FILE { FOLDER } else { FILE };
        repo.write(now.0, now.1);
        repo.commit_all("second");
        let kept = git.stash_pop(&place(&repo), 0).unwrap_err();
        let name = match stashed == FILE {
            true => "n~Stashed changes",
            false => "n~Updated upstream",
        };
        assert!(kept.0.contains(name), "{kept}");
        assert_eq!(read(&dir.path().join(name)).as_deref(), Some("a file\n"));
        assert_eq!(
            read(&dir.path().join("n/in")).as_deref(),
            Some("in a folder\n")
        );
        assert_eq!(git.stashes(&place(&repo)).unwrap().len(), 1);
    }
}

/// As git: the name is one no side has, and a file of the person's at it refuses the merge.
#[test]
fn the_name_beside_the_folder_goes_over_nothing() {
    let (dir, repo) = parted(false, None, FILE, FOLDER);
    repo.write("n~side", MINE);
    let theirs = Sha::new(repo.sha("side"));
    let merging = Merging {
        name: "side".into(),
        ..Merging::default()
    };
    let refused = Gix::default().merge(&place(&repo), &theirs, &merging);
    assert!(refused.unwrap_err().0.contains("n~side"));
    assert_eq!(read(&dir.path().join("n~side")).as_deref(), Some(MINE));
    assert!(!repo.git_dir().join("MERGE_HEAD").exists());
    stage(&repo, "n~side");
    commit(&repo);
    assert_eq!(merge_side(&repo), ["n~side_0 added_by_them"]);
    assert_eq!(read(&dir.path().join("n~side")).as_deref(), Some(MINE));
}

/// A name that sorts between the file's and the folder's hides the two from libgit2, which then answers a merge with a
/// file and a folder of one name.
#[test]
fn a_name_between_the_two_hides_no_conflict() {
    for (theirs, ours, left) in [
        (FOLDER, FILE, "n~HEAD added_by_us"),
        (FILE, FOLDER, "n~side added_by_them"),
    ] {
        let (dir, repo) = parted(false, Some("n-x"), theirs, ours);
        assert_eq!(merge_side(&repo), [left]);
        for (path, text) in [("n/in", "in a folder\n"), ("n-x", "more\n")] {
            assert_eq!(read(&dir.path().join(path)).as_deref(), Some(text));
        }
    }
}

/// One new file of one text, which one side can run: git leaves the modes to the person, where libgit2 picks one.
#[test]
fn two_modes_of_one_new_file_are_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a\n");
    repo.commit_all("first");
    super::written::beside(&repo, &[(0o100_755, "run", "text\n")]);
    repo.write("run", "text\n");
    repo.commit_all("ours");
    assert_eq!(merge_side(&repo), ["run both_added"]);
    assert_eq!(conflicts(&repo), ["run 23"]);
    assert_eq!(read(&dir.path().join("run")).as_deref(), Some("text\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(dir.path().join("run")).unwrap();
        assert_eq!(mode.permissions().mode() & 0o111, 0, "ours is not run");
    }
}
