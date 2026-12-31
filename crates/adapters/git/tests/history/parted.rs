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

/// The name is one no side has, as in git, and none the disk has: git refuses the merge for a file of the person's at it, or
/// writes over one an ignore rule names.
#[test]
fn the_name_beside_the_folder_goes_over_nothing() {
    for tracked in [false, true] {
        let (dir, repo) = parted(false, None, FILE, FOLDER);
        repo.write("n~side", MINE);
        if tracked {
            stage(&repo, "n~side");
            commit(&repo);
        }
        assert_eq!(merge_side(&repo), ["n~side_0 added_by_them"]);
        assert_eq!(read(&dir.path().join("n~side")).as_deref(), Some(MINE));
        let theirs = read(&dir.path().join("n~side_0"));
        assert_eq!(theirs.as_deref(), Some("a file\n"));
    }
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

/// Two sides from `base`, each the files it has beside `a.txt`; `main` checked out.
fn sides(
    base: &[(&str, &str)],
    ours: &[(&str, &str)],
    theirs: &[(&str, &str)],
) -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    let holds = |files: &[(&str, &str)], message: &str| {
        for entry in std::fs::read_dir(dir.path()).unwrap() {
            let at = entry.unwrap().path();
            match at.is_dir() {
                true if at.ends_with(".git") => {}
                true => std::fs::remove_dir_all(at).unwrap(),
                false => std::fs::remove_file(at).unwrap(),
            }
        }
        repo.write("a.txt", "a\n");
        for (path, text) in files {
            repo.write(path, text);
        }
        repo.commit_all(message)
    };
    let first = holds(base, "first");
    let side = holds(theirs, "side work");
    repo.branch("side", &side);
    repo.set_ref("refs/heads/main", &first);
    holds(ours, "ours");
    (dir, repo)
}

const BASE: &str = "0\n1\n2\n3\nbase\n";
const OURS: &str = "0\n1\n2\n3\nours\n";
const THEIRS: &str = "0\n1\n2\n3\ntheirs\n";

/// A file the other side renamed into a folder of its name is one file with two edits: it is merged there, and nothing
/// goes beside the folder. The same where we renamed it.
#[test]
fn a_file_renamed_into_a_folder_of_its_name_is_merged_there() {
    for ours_renamed in [false, true] {
        let (ours, theirs) = match ours_renamed {
            true => ("w/in", "w"),
            false => ("w", "w/in"),
        };
        let (dir, repo) = sides(&[("w", BASE)], &[(ours, OURS)], &[(theirs, THEIRS)]);
        merge_side(&repo);
        let merged = read(&dir.path().join("w/in")).unwrap();
        for part in ["<<<<<<<", "ours\n", "theirs\n", ">>>>>>>"] {
            assert!(merged.contains(part), "{ours_renamed}: {part}: {merged}");
        }
        let beside: Vec<_> = (std::fs::read_dir(dir.path()).unwrap())
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.contains('~'))
            .collect();
        assert_eq!(beside, [""; 0], "{ours_renamed}");
    }
}

/// A folder only the ancestor has stands nowhere: no file makes way for it.
#[test]
fn a_folder_both_sides_left_moves_no_file() {
    let (_dir, repo) = sides(
        &[("deep/z", BASE)],
        &[("deep", THEIRS), ("-other", OURS)],
        &[("deep", THEIRS)],
    );
    merge_side(&repo);
    let held = conflicts(&repo);
    assert!(!held.iter().any(|path| path.contains('~')), "{held:?}");
}

/// A file both sides renamed is taken off its old name, and off that name alone: one we have under it in another case is
/// another file.
#[test]
fn a_file_of_the_old_name_in_another_case_stays() {
    let (dir, repo) = sides(
        &[("r", BASE)],
        &[("R", "another\n"), ("x", OURS)],
        &[("w", THEIRS)],
    );
    let folds = dir.path().join("A.TXT").exists();
    repo.config(&format!("[core]\n\tignorecase = {folds}\n"));
    merge_side(&repo);
    let there = read(&dir.path().join("R"));
    assert_eq!(there.as_deref(), Some("another\n"));
}

/// Two conflicts whose names are one file on this disk have room for one text: nothing moves, where one side's would be
/// nowhere.
#[test]
fn two_conflicts_that_are_one_file_here_move_nothing() {
    const OTHER: [&str; 3] = ["a\nb\nc\nd\ne\n", "a\nb\nc\nd\nmine\n", "a\nb\nc\nd\nits\n"];
    let (dir, repo) = sides(
        &[("r", BASE), ("s", OTHER[0])],
        &[("P", OURS), ("t", OTHER[1])],
        &[("q", THEIRS), ("p", OTHER[2])],
    );
    if !dir.path().join("A.TXT").exists() {
        return;
    }
    repo.config("[core]\n\tignorecase = true\n");
    let merging = Merging {
        name: "side".into(),
        ..Merging::default()
    };
    let theirs = Sha::new(repo.sha("side"));
    let refused = Gix::default().merge(&place(&repo), &theirs, &merging);
    let why = refused.map(|_| ()).unwrap_err().0;
    assert!(why.contains("one file on this disk"), "{why}");
    assert_eq!(read(&dir.path().join("P")).as_deref(), Some(OURS));
    assert_eq!(read(&dir.path().join("t")).as_deref(), Some(OTHER[1]));
    assert!(!dir.path().join("q").exists());
    assert!(!repo.git_dir().join("MERGE_HEAD").exists());
}

/// A file whose name one side wrote in another case, and both edited, is one file: it is merged with its marks.
#[test]
fn a_name_one_side_wrote_in_another_case_is_merged() {
    for (ours, theirs) in [("R", "r"), ("r", "R")] {
        let (dir, repo) = sides(&[("r", BASE)], &[(ours, OURS)], &[(theirs, THEIRS)]);
        let folds = dir.path().join("A.TXT").exists();
        repo.config(&format!("[core]\n\tignorecase = {folds}\n"));
        merge_side(&repo);
        // as git: one of two names on a disk that tells them apart, the one a side gave it
        let name = if folds { ours } else { "R" };
        let merged = read(&dir.path().join(name)).unwrap();
        for part in ["<<<<<<<", "ours\n", "theirs\n", ">>>>>>>"] {
            assert!(merged.contains(part), "{ours}: {part}: {merged}");
        }
    }
}

/// Where libgit2 writes the two sides of a conflict beside its path, no file stays at the path: one side alone there, with
/// no mark, would be taken for the merge of both.
#[test]
fn a_conflict_written_beside_its_path_leaves_no_side_there_unmarked() {
    let (dir, repo) = sides(
        &[("r", BASE)],
        &[("r", BASE), ("d", OURS)],
        &[("d", THEIRS), ("e", "0\n1\n2\n3\nelse\n")],
    );
    merge_side(&repo);
    let there = read(&dir.path().join("d"));
    assert!(there.is_none_or(|text| text.contains("<<<<<<<")));
    let mut texts = String::new();
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        texts += &read(&entry.unwrap().path()).unwrap_or_default();
    }
    assert!(
        texts.contains("ours\n") && texts.contains("theirs\n"),
        "{texts}"
    );
}
