//! What the door writes stands, under the name it was asked for, or the verb is refused with every file as it was
//! (D-38(2)). Every repository here is a throwaway one, since these verbs delete files.

use std::path::Path;

use specforge_effects::git::{
    ConflictSide, DiffQuery, DiffSide, Git, Removal, ResetMode, Restoring, Sha, Staging, SwitchTo,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{MINE, VERBS, commit, everything, forked, read, side, stage};
use super::place;

/// The branch `side` at a commit on `HEAD` that holds its files and `entries` (mode, path, text), put there by hand: an
/// index by its path alone takes any name git takes, two that differ in case too.
pub(super) fn beside(repo: &Repo, entries: &[(u32, &str, &str)]) {
    let own = git2::Repository::open(repo.dir()).unwrap();
    let head = own.head().unwrap().peel_to_commit().unwrap();
    let mut index = git2::Index::new().unwrap();
    index.read_tree(&head.tree().unwrap()).unwrap();
    let zero = git2::IndexTime::new(0, 0);
    for (mode, path, text) in entries {
        let id = own.blob(text.as_bytes()).unwrap();
        index
            .add(&git2::IndexEntry {
                ctime: zero,
                mtime: zero,
                dev: 0,
                ino: 0,
                mode: *mode,
                uid: 0,
                gid: 0,
                file_size: 0,
                id,
                flags: 0,
                flags_extended: 0,
                path: path.as_bytes().to_vec(),
            })
            .unwrap();
    }
    let tree = index.write_tree_to(&own).unwrap();
    committed(&own, tree, &head);
}

/// `side` at a commit of `tree` on `head`.
fn committed(own: &git2::Repository, tree: git2::Oid, head: &git2::Commit<'_>) {
    let who = git2::Signature::new("a", "a@x", &git2::Time::new(1_700_000_000, 0)).unwrap();
    let tree = own.find_tree(tree).unwrap();
    let made = own.commit(None, &who, &who, "by hand", &tree, &[head]);
    (own.reference("refs/heads/side", made.unwrap(), true, "by hand")).unwrap();
}

/// Whether the disk takes two names that differ in case for one, said in the configuration as `git init` does.
fn folds(repo: &Repo) -> bool {
    let folds = repo.dir().join("A.TXT").exists();
    repo.config(&format!("[core]\n\tignorecase = {folds}\n"));
    folds
}

/// Names git keeps as they are and a pattern, a prefix or a comment would read otherwise.
#[cfg(unix)]
const NAMES: &[&str] = &[
    "logs\\out.txt",
    "win\\dir/in",
    "win\\dir/*in",
    "a\\",
    "\\*",
    "#x",
    "!x",
    "!",
    ":x",
    ":(glob)x",
    "*",
    "?",
    "a[1]",
    "[ab]/c",
    " lead",
    "trail ",
    "folder /in",
    "-",
    "q\"uote",
    "tab\tin",
    "new\nline",
    "caf\u{e9}",
];

/// RR23-03: libgit2 looks for the names it is given by the beginning they share, and reads a backslash there as an escape:
/// the old file was deleted, nothing written, and the stash dropped.
#[cfg(unix)]
#[test]
fn a_file_is_written_under_any_name_git_takes() {
    let git = Gix::default();
    for name in NAMES {
        for beside_it in [None, Some(format!("{name}.other"))] {
            let dir = tempfile::tempdir().unwrap();
            let repo = Repo::init(dir.path());
            let both: Vec<&str> = std::iter::once(*name).chain(beside_it.as_deref()).collect();
            let hold = |text: &str| both.iter().for_each(|name| _ = repo.write(name, text));
            let holds = |text: &str, after: &str| {
                for name in &both {
                    let there = read(&dir.path().join(name));
                    assert_eq!(there.as_deref(), Some(text), "{name:?} after {after}");
                }
                let entries = git.status(&place(&repo)).unwrap().entries;
                assert_eq!(entries.is_empty(), text != MINE, "{after}: {entries:?}");
            };
            repo.write("a.txt", "a\n");
            hold("one\n");
            let first = repo.commit_all("first");
            hold("two\n");
            repo.commit_all("second");
            repo.branch("side", &first);
            let at = place(&repo);
            git.switch(&at, "side", SwitchTo::Existing).unwrap();
            holds("one\n", "switch");
            git.switch(&at, "main", SwitchTo::Existing).unwrap();
            git.reset(&at, &Sha::new(first), "side", ResetMode::Hard)
                .unwrap();
            holds("one\n", "reset --hard");
            hold(MINE);
            // an edit is seen under any name, so nothing goes over it
            let refused = git.switch(&at, "side", SwitchTo::Existing);
            refused.unwrap();
            git.stash_push(&at, None, false).unwrap().unwrap();
            holds("one\n", "stash push");
            git.stash_pop(&at, 0).unwrap();
            holds(MINE, "stash pop");
            git.restore(&at, &everything(), &Restoring::default())
                .unwrap();
            holds("one\n", "restore");
        }
    }
}

/// RR23-03, the same beginning read when the files are compared: an edit nobody saw was written over.
#[cfg(unix)]
#[test]
fn an_edit_is_seen_under_any_name_git_takes() {
    let git = Gix::default();
    for name in NAMES {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::init(dir.path());
        repo.write("a.txt", "a\n").write(name, "one\n");
        let first = repo.commit_all("first");
        repo.write(name, "two\n");
        repo.commit_all("second");
        repo.branch("side", &first).write(name, MINE);
        let refused = git.switch(&place(&repo), "side", SwitchTo::Existing);
        assert!(
            refused.is_err_and(|e| e.0.contains("local changes")),
            "{name:?}"
        );
        assert_eq!(read(&dir.path().join(name)).as_deref(), Some(MINE));
        let removal = specforge_effects::git::Removal::default();
        let spec = format!(":(literal){name}");
        let removed = git.remove(&place(&repo), &[spec], removal);
        assert!(removed.is_err(), "rm {name:?}");
        assert_eq!(read(&dir.path().join(name)).as_deref(), Some(MINE));
    }
}

/// RR23-02: the file of an entry in another case is written over only when it is as the index has it.
#[test]
fn an_edit_stays_where_the_other_side_adds_the_name_in_another_case() {
    for (mine, theirs) in [("a.txt", "A.TXT"), ("dir/one", "Dir/One")] {
        for (name, verb) in &VERBS[2..6] {
            let (dir, repo) = forked();
            if !folds(&repo) {
                return;
            }
            beside(&repo, &[(0o100_644, theirs, "theirs\n")]);
            repo.write(mine, MINE);
            assert!(verb(&place(&repo), &repo).is_err(), "{name}: {mine}");
            assert_eq!(
                read(&dir.path().join(mine)).as_deref(),
                Some(MINE),
                "{name}"
            );
        }
    }
}

/// RR23-09: git keeps two entries that are one file on this disk, and the next commit records both.
#[test]
fn an_index_keeps_two_names_that_differ_in_case() {
    let names = |repo: &Repo| -> Vec<String> {
        let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
        let mut names: Vec<String> = (index.iter())
            .map(|entry| String::from_utf8(entry.path).unwrap())
            .filter(|name| name.eq_ignore_ascii_case("two.txt"))
            .collect();
        names.sort();
        names
    };
    for (name, verb) in &VERBS[1..6] {
        let (_dir, repo) = forked();
        folds(&repo);
        beside(
            &repo,
            &[
                (0o100_644, "TWO.txt", "upper\n"),
                (0o100_644, "two.txt", "lower\n"),
            ],
        );
        verb(&place(&repo), &repo).unwrap();
        assert_eq!(names(&repo), ["TWO.txt", "two.txt"], "{name}");
        // git writes them in the index's order, so the last one stands
        let there = read(&repo.dir().join("two.txt"));
        assert_eq!(there.as_deref(), Some("lower\n"), "{name}");
    }
    let (_dir, repo) = forked();
    folds(&repo);
    beside(
        &repo,
        &[
            (0o100_644, "TWO.txt", "one text\n"),
            (0o100_644, "two.txt", "one text\n"),
        ],
    );
    VERBS[2].1(&place(&repo), &repo).unwrap();
    repo.write("later.txt", "later\n");
    stage(&repo, "later.txt");
    commit(&repo);
    let own = git2::Repository::open(repo.dir()).unwrap();
    let tree = own.head().unwrap().peel_to_tree().unwrap();
    assert!(tree.get_name("TWO.txt").is_some() && tree.get_name("two.txt").is_some());
    // a clone and a linked worktree too
    let into = tempfile::tempdir().unwrap();
    let (clone, linked) = (into.path().join("clone"), into.path().join("linked"));
    (Gix::default().clone_local(&place(&repo), &clone)).unwrap();
    assert_eq!(names(&Repo::at(&clone)), ["TWO.txt", "two.txt"], "clone");
    (Gix::default().switch(&place(&repo), "main", SwitchTo::Existing)).unwrap();
    (Gix::default().worktree_add(&place(&repo), &linked, "side")).unwrap();
    let index = Repo::at(&linked).open().index_path();
    let index = git2::Index::open(&index).unwrap();
    assert!(index.get_path(Path::new("TWO.txt"), 0).is_some());
    assert!(index.get_path(Path::new("two.txt"), 0).is_some());
}

/// As git: `add` stages the one file of two such entries under the one it is of, and leaves the other its text.
#[test]
fn staging_every_file_leaves_two_names_of_one_file_their_texts() {
    let (_dir, repo) = forked();
    if !folds(&repo) {
        return;
    }
    beside(
        &repo,
        &[
            (0o100_644, "TWO.txt", "upper\n"),
            (0o100_644, "two.txt", "lower\n"),
        ],
    );
    (Gix::default().switch(&place(&repo), "side", SwitchTo::Existing)).unwrap();
    let texts = || {
        let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
        ["TWO.txt", "two.txt"].map(|name| index.get_path(Path::new(name), 0).unwrap().id)
    };
    let before = texts();
    for staging in [
        Staging {
            add: everything(),
            ..Staging::default()
        },
        Staging {
            all: true,
            ..Staging::default()
        },
    ] {
        Gix::default().stage(&place(&repo), &staging).unwrap();
        assert_eq!(texts(), before, "{staging:?}");
    }
}

/// The two names of one file, `side` checked out with a text for each, where this disk takes them for one.
fn two_names() -> Option<(tempfile::TempDir, Repo)> {
    let (dir, repo) = forked();
    if !folds(&repo) {
        return None;
    }
    beside(
        &repo,
        &[
            (0o100_644, "TWO.txt", "upper\n"),
            (0o100_644, "two.txt", "lower\n"),
        ],
    );
    (Gix::default().switch(&place(&repo), "side", SwitchTo::Existing)).unwrap();
    Some((dir, repo))
}

/// As git: a text neither of two names of one file has is staged under the last, and the other keeps its own.
#[test]
fn an_edit_of_two_names_of_one_file_is_staged_under_one() {
    for all in [true, false] {
        let Some((_dir, repo)) = two_names() else {
            return;
        };
        let text = |name: &str| {
            let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
            index.get_path(Path::new(name), 0).unwrap().id
        };
        let upper = text("TWO.txt");
        repo.write("two.txt", MINE);
        let staging = Staging {
            add: if all { Vec::new() } else { everything() },
            all,
            ..Staging::default()
        };
        Gix::default().stage(&place(&repo), &staging).unwrap();
        assert_eq!(text("TWO.txt"), upper, "{all}");
        let mine = git2::Oid::hash_object(git2::ObjectType::Blob, MINE.as_bytes()).unwrap();
        assert_eq!(text("two.txt"), mine, "{all}");
    }
}

/// As git: a new file's folder is spelled as the files that stay in the index spell it, not as one that goes with it.
#[test]
fn a_folder_is_spelled_as_the_files_that_stay_spell_it() {
    let (_dir, repo) = forked();
    if !folds(&repo) {
        return;
    }
    beside(
        &repo,
        &[(0o100_644, "D/x", "x\n"), (0o100_644, "d/y", "y\n")],
    );
    (Gix::default().switch(&place(&repo), "side", SwitchTo::Existing)).unwrap();
    repo.delete("D/x").write("D/x/mine", MINE);
    let staging = Staging {
        add: everything(),
        ..Staging::default()
    };
    Gix::default().stage(&place(&repo), &staging).unwrap();
    let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
    let names: Vec<_> = (index.iter())
        .map(|entry| String::from_utf8(entry.path).unwrap())
        .filter(|name| name.to_lowercase().starts_with("d/"))
        .collect();
    assert_eq!(names, ["d/x/mine", "d/y"]);
}

/// As git, which looks at each file once those before it are written: the last of two names of one file stands, however
/// often they are put back.
#[test]
fn restoring_two_names_of_one_file_leaves_the_last() {
    let Some((dir, repo)) = two_names() else {
        return;
    };
    let head = Restoring {
        staged: true,
        worktree: true,
        ..Restoring::default()
    };
    for restoring in [Restoring::default(), Restoring::default(), head] {
        (Gix::default().restore(&place(&repo), &everything(), &restoring)).unwrap();
        let there = read(&dir.path().join("two.txt"));
        assert_eq!(there.as_deref(), Some("lower\n"), "{restoring:?}");
    }
}

/// As git: the folder of a file the person deleted already goes with the file's entry, when nothing else is in it.
#[test]
fn the_folder_a_deleted_file_leaves_empty_goes_with_its_entry() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a\n");
    let first = repo.commit_all("first");
    repo.write("d/e/x", "x\n").write("f/x", "x\n");
    repo.commit_all("second");
    repo.branch("side", &first);
    repo.delete("d/e/x").delete("f/x").write("f/mine", MINE);
    (Gix::default().switch(&place(&repo), "side", SwitchTo::Existing)).unwrap();
    assert!(!dir.path().join("d").exists());
    assert_eq!(read(&dir.path().join("f/mine")).as_deref(), Some(MINE));
}

/// macOS keeps a name as it was written, and the index holds it composed: git composes every name it is given, typed or
/// listed.
#[cfg(target_os = "macos")]
#[test]
fn a_name_typed_decomposed_is_the_one_the_index_holds() {
    const COMPOSED: &str = "caf\u{e9}.txt";
    const TYPED: &str = "cafe\u{301}.txt";
    let (dir, repo) = forked();
    repo.config("[core]\n\tprecomposeunicode = true\n");
    repo.write(COMPOSED, "one\n");
    stage(&repo, TYPED);
    commit(&repo);
    let (git, at) = (Gix::default(), place(&repo));
    assert_eq!(git.status(&at).unwrap().entries, []);
    repo.write(COMPOSED, MINE);
    let head = Sha::new(git.head(&at).unwrap().oid.unwrap());
    let query = DiffQuery {
        base: Some(head.clone()),
        head: DiffSide::Worktree,
        paths: vec![TYPED.into()],
        patch: false,
        hunks: false,
        renames: false,
        budget: None,
    };
    assert_eq!(git.diff(&at, &query).unwrap().len(), 1);
    let blob = git.blob(&at, &format!("HEAD:{TYPED}")).unwrap();
    assert_eq!(blob.unwrap().bytes.as_deref(), Some(&b"one\n"[..]));
    let listed = git.blobs(&at, &head, &[TYPED.into()]).unwrap();
    assert_eq!(listed[0].1.as_deref(), Some(&b"one\n"[..]));
    (git.restore(&at, &[TYPED.into()], &Restoring::default())).unwrap();
    assert_eq!(read(&dir.path().join(COMPOSED)).as_deref(), Some("one\n"));
    let removed = git.remove(&at, &[TYPED.into()], Removal::default());
    assert_eq!(removed.unwrap(), [COMPOSED]);
}

/// As git: a name is what the disk spells so, in the case it has there, and another one stages nothing.
#[test]
fn a_name_typed_in_another_case_names_no_file() {
    let (_dir, repo) = forked();
    if !folds(&repo) {
        return;
    }
    repo.write("docs/new.txt", "new\n");
    for other in ["DOCS", "docs/NEW.txt", "A.TXT"] {
        repo.write("a.txt", MINE);
        stage(&repo, other);
        assert_eq!(super::door::staged(&repo), [""; 0], "{other}");
    }
    stage(&repo, "docs");
    assert_eq!(super::door::staged(&repo), ["Added docs/new.txt"]);
}

/// As git, which takes the untracked files off first: a file put back is written by the attributes that are then there.
#[test]
fn a_stash_writes_by_no_attributes_it_takes_off() {
    let (dir, repo) = forked();
    repo.write(".gitattributes", "*.txt text eol=crlf\n")
        .write("a.txt", "mine\r\n");
    let was = git2::Repository::open(repo.dir()).unwrap();
    let head = was.head().unwrap().peel_to_tree().unwrap();
    let blob = head.get_name("a.txt").unwrap().id();
    let text = String::from_utf8(was.find_blob(blob).unwrap().content().to_vec()).unwrap();
    (Gix::default().stash_push(&place(&repo), None, true)).unwrap();
    assert_eq!(read(&dir.path().join("a.txt")), Some(text));
    assert_eq!(Gix::default().status(&place(&repo)).unwrap().entries, []);
}

/// RR23-06: what cannot be written is known before a file is taken off the disk.
#[test]
fn a_path_that_cannot_be_written_refuses_with_nothing_moved() {
    for path in [".gitmodules", "sub/.gitattributes", ".gitignore"] {
        for (name, verb) in &VERBS[1..6] {
            let (dir, repo) = forked();
            beside(
                &repo,
                &[(0o100_644, "a.txt", "side\n"), (0o120_000, path, "a.txt")],
            );
            // only a link named `.gitmodules` is refused by git too: the other two are written as any link
            let done = verb(&place(&repo), &repo);
            if path != ".gitmodules" {
                done.unwrap();
                continue;
            }
            assert!(done.is_err(), "{name}");
            for file in ["a.txt", "b.txt", "c.txt"] {
                assert!(dir.path().join(file).exists(), "{name}: {file}");
            }
            let status = Gix::default().status(&place(&repo)).unwrap();
            assert_eq!(status.entries, [], "{name}");
        }
    }
}

/// RR23-06: an object that is not there is no surprise in the middle either.
#[test]
fn a_file_whose_text_the_repository_lacks_refuses_with_nothing_moved() {
    for (name, verb) in &VERBS[1..6] {
        let (_dir, repo) = forked();
        let own = git2::Repository::open(repo.dir()).unwrap();
        let tree = own.revparse_single("side^{tree}").unwrap();
        let new = tree.as_tree().unwrap().get_name("new.txt").unwrap().id();
        let hex = new.to_string();
        let object = (repo.git_dir().join("objects"))
            .join(&hex[..2])
            .join(&hex[2..]);
        std::fs::remove_file(object).unwrap();
        assert!(verb(&place(&repo), &repo).is_err(), "{name}");
        let status = Gix::default().status(&place(&repo)).unwrap();
        assert_eq!(status.entries, [], "{name}");
    }
}

/// A failure nobody can know before: what was taken off the disk is put back.
#[cfg(unix)]
#[test]
fn a_verb_that_fails_in_the_middle_puts_every_file_back() {
    use std::os::unix::fs::PermissionsExt;
    for (name, verb) in &VERBS[1..6] {
        let (dir, repo) = forked();
        beside(
            &repo,
            &[
                (0o100_644, "a.txt", "side\n"),
                (0o100_644, "dir/three", "side\n"),
                (0o100_755, "zz/new", "side\n"),
            ],
        );
        let shut = dir.path().join("dir");
        let mode = |mode| std::fs::set_permissions(&shut, PermissionsExt::from_mode(mode)).unwrap();
        mode(0o555);
        if std::fs::write(shut.join("probe"), "").is_ok() {
            return; // the superuser writes anywhere
        }
        let done = verb(&place(&repo), &repo);
        mode(0o755);
        let why = done.unwrap_err();
        assert!(why.0.contains("three"), "{name}: {why}");
        assert_eq!(read(&dir.path().join("a.txt")).as_deref(), Some("a.txt\n"));
        assert!(!dir.path().join("zz").exists(), "{name}");
        let status = Gix::default().status(&place(&repo)).unwrap();
        assert_eq!(status.entries, [], "{name}");
    }
}

/// RR23-10: `git fsck` refuses such a tree, and a verb says so rather than panics.
#[test]
fn a_tree_with_an_absolute_name_is_refused() {
    for (name, verb) in &VERBS[1..7] {
        let (_dir, repo) = forked();
        let own = git2::Repository::open(repo.dir()).unwrap();
        let blob = own.blob(b"text\n").unwrap();
        let mut tree = b"100644 /abs\0".to_vec();
        tree.extend(blob.as_bytes());
        let tree = (own.odb().unwrap())
            .write(git2::ObjectType::Tree, &tree)
            .unwrap();
        let head = own.head().unwrap().peel_to_commit().unwrap();
        committed(&own, tree, &head);
        if *name == "revert HEAD" {
            continue;
        }
        let refused = verb(&place(&repo), &repo).unwrap_err();
        assert!(refused.0.contains("/abs"), "{name}: {refused}");
        for paths in [everything(), vec!["*.txt".into()]] {
            let from_side = Restoring {
                source: Some(side(&repo)),
                ..Restoring::default()
            };
            let refused = Gix::default().restore(&place(&repo), &paths, &from_side);
            assert!(refused.unwrap_err().0.contains("/abs"));
        }
        let status = Gix::default().status(&place(&repo)).unwrap();
        assert_eq!(status.entries, [], "{name}");
    }
}

/// RR23-10: an index that has such a name, read there from the tree, panics no verb either, and `reset` puts it right.
#[test]
fn an_index_with_an_absolute_name_panics_no_verb() {
    let spoiled = || {
        let (dir, repo) = forked();
        let own = git2::Repository::open(repo.dir()).unwrap();
        let blob = own.blob(b"text\n").unwrap();
        let mut index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
        let mut entry = index.get_path(Path::new("a.txt"), 0).unwrap();
        (entry.id, entry.path) = (blob, b"/abs".to_vec());
        index.add(&entry).unwrap();
        index.write().unwrap();
        (dir, repo)
    };
    for (name, verb) in VERBS {
        let (dir, repo) = spoiled();
        let _ = verb(&place(&repo), &repo);
        let there = read(&dir.path().join("a.txt"));
        assert!(
            there.is_some() || *name == "rm -r -f .",
            "{name}: a.txt went"
        );
    }
    let (_dir, repo) = spoiled();
    let (git, at) = (Gix::default(), place(&repo));
    let _ = git.status(&at);
    let query = DiffQuery {
        base: Some(side(&repo)),
        head: DiffSide::Index,
        paths: vec!["abs".into(), "a.txt".into()],
        patch: true,
        hunks: true,
        renames: true,
        budget: None,
    };
    let _ = git.diff(&at, &query);
    let head = Sha::new(git.head(&at).unwrap().oid.unwrap());
    git.reset(&at, &head, "HEAD", ResetMode::Mixed).unwrap();
    assert_eq!(git.status(&at).unwrap().entries, []);
}

/// RR23-11: a side that deleted the file has it deleted, as in git; the conflict stays until it is resolved.
#[test]
fn a_side_that_deleted_a_file_is_taken_as_a_deletion() {
    for (taken, kept, gone) in [
        (ConflictSide::Theirs, "side\n", "b.txt"),
        (ConflictSide::Ours, "ours\n", "c.txt"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::init(dir.path());
        for name in ["a.txt", "b.txt", "c.txt"] {
            repo.write(name, format!("{name}\n"));
        }
        let first = repo.commit_all("first");
        repo.branch("side", &first).head_on("side");
        repo.write("a.txt", "side\n").write("c.txt", "side\n");
        repo.delete("b.txt");
        repo.commit_all("side");
        repo.head_on("main").write("a.txt", "ours\n");
        repo.write("b.txt", "ours\n").delete("c.txt");
        repo.commit_all("second");
        VERBS[3].1(&place(&repo), &repo).unwrap();
        let one_side = Restoring {
            side: Some(taken),
            ..Restoring::default()
        };
        (Gix::default().restore(&place(&repo), &everything(), &one_side)).unwrap();
        assert_eq!(
            read(&dir.path().join("a.txt")).as_deref(),
            Some(kept),
            "{taken:?}"
        );
        assert!(!dir.path().join(gone).exists(), "{taken:?}: {gone}");
        let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
        assert_eq!(index.conflicts().unwrap().count(), 3, "{taken:?}");
    }
}
