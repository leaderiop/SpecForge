//! What a path a person types to stage comes to: the files it takes in, or a refusal that says why there is none. It is never
//! passed over without a word. Every repository here is a throwaway one.

use specforge_effects::git::{Git, Recording, Restoring, Staging};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{MINE, commit, forked, stage, staged};
use super::place;
use super::writes::commit_only;
use super::written::folds;

/// `verb` over in a while, or the test ends: a pipe that is opened waits for who writes to it.
pub(crate) fn ends<T: Send + 'static>(verb: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, over) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(verb()));
    (over.recv_timeout(std::time::Duration::from_secs(60))).expect("the verb does not end")
}

/// What stands in the index, and staging `paths`.
fn staging(repo: &Repo, add: &[&str], force: bool) -> (Vec<String>, Result<(), String>) {
    let staging = Staging {
        add: add.iter().map(ToString::to_string).collect(),
        force,
        ..Staging::default()
    };
    let at = place(repo);
    let done = ends(move || Gix::default().stage(&at, &staging).map_err(|e| e.0));
    let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
    let has = index
        .iter()
        .map(|entry| String::from_utf8(entry.path).unwrap());
    (has.collect(), done)
}

/// A repository inside the worktree is one path, as in a listing: a file of it is never staged, and the commit it is at
/// keeps its entry.
#[test]
fn a_path_in_a_repository_of_its_own_is_refused() {
    for tracked in [true, false] {
        for add in [
            &["repo/f"][..],
            &["repo/d/g"],
            &["repo/d"],
            &["repo/f", "a.txt"],
        ] {
            for force in [false, true] {
                let (dir, repo) = forked();
                let inner = Repo::init(&dir.path().join("repo"));
                inner.write("f", "f\n").write("d/g", "g\n");
                inner.commit_all("inner");
                if tracked {
                    staging(&repo, &["repo"], false).1.unwrap();
                    commit(&repo);
                }
                inner.write("f", "edited\n");
                repo.write("a.txt", MINE);
                let was = staging(&repo, &[], false).0;
                assert_eq!(was.contains(&"repo".to_string()), tracked);
                let (now, done) = staging(&repo, add, force);
                let why = done.unwrap_err();
                assert!(why.contains("is in repo, a repository of its own"), "{why}");
                assert_eq!(now, was, "{add:?}");
                assert_eq!(staged(&repo), [""; 0], "{add:?}");
            }
        }
    }
}

/// A pipe, a socket or a device is nothing git keeps: named, or in the place of a file, it is refused and never opened;
/// beside others it is passed over, as in a listing.
#[cfg(unix)]
#[test]
fn what_is_no_file_is_refused_and_never_opened() {
    let pipe = |repo: &Repo, name: &str| {
        let made = std::process::Command::new("/usr/bin/mkfifo")
            .arg(repo.dir().join(name))
            .status();
        assert!(made.unwrap().success());
    };
    let (_dir, repo) = forked();
    pipe(&repo, "pipe");
    let _socket = std::os::unix::net::UnixListener::bind(repo.dir().join("sock")).unwrap();
    repo.write("a.txt", MINE);
    let was = staging(&repo, &[], false).0;
    for add in [
        &["pipe"][..],
        &["sock"],
        &["a.txt", "pipe"],
        &["pipe", "a.txt"],
    ] {
        for force in [false, true] {
            let (now, done) = staging(&repo, add, force);
            let why = done.unwrap_err();
            assert!(why.contains("is no file, link or folder"), "{why}");
            assert_eq!(now, was);
            assert_eq!(staged(&repo), [""; 0], "{add:?}");
        }
    }
    staging(&repo, &["*"], false).1.unwrap();
    assert_eq!(staged(&repo), ["Modified a.txt"]);
    commit(&repo);
    std::fs::remove_file(repo.dir().join("a.txt")).unwrap();
    pipe(&repo, "a.txt");
    let at = place(&repo);
    let stashed = ends(move || Gix::default().stash_push(&at, None, false));
    let why = stashed.unwrap_err();
    assert!(why.0.contains("is no file, link or folder"), "{why}");
    assert!(!repo.dir().join("a.txt").is_file());
    let at = place(&repo);
    let alone = ends(move || {
        let git = Gix::default();
        let mut held = git.hold_index(&at).unwrap();
        held.only(&["a.txt".to_string()])
    });
    let why = alone.unwrap_err();
    assert!(why.0.contains("is no file, link or folder"), "{why}");
}

/// A name typed in another case is a file of the worktree's by the folders on the way to it, or it is refused: what is typed is
/// never passed over without a word, alone or with others. One with its slash is such a folder, as in git.
#[test]
fn a_name_typed_in_another_case_is_staged_or_refused() {
    let made = |index: &str, disk: &str| {
        let (dir, repo) = forked();
        repo.write(&format!("{index}/x"), "x\n")
            .write(".gitignore", "*.o\n");
        for path in [&format!("{index}/x"), ".gitignore"] {
            stage(&repo, path);
        }
        repo.commit("with a folder");
        for (from, to) in [(index, "between"), ("between", disk)] {
            std::fs::rename(dir.path().join(from), dir.path().join(to)).unwrap();
        }
        for path in ["new", "Sub/deep", "k.o"] {
            repo.write(&format!("{disk}/{path}"), "new\n");
        }
        repo.write("Fresh/Two/two", "new\n")
            .write("New.txt", "new\n");
        repo.write("objs/z.o", "new\n").write("a.txt", MINE);
        std::fs::create_dir(dir.path().join("empty")).unwrap();
        (dir, repo)
    };
    let (_dir, plain) = forked();
    if !folds(&plain) {
        return;
    }
    // (the folder in the index, on the disk, what is typed, whether forced, what is staged or the name it says)
    type Row<'r> = (
        &'r str,
        &'r str,
        &'r [&'r str],
        bool,
        Result<&'r [&'r str], &'r str>,
    );
    let rows: &[Row] = &[
        (
            "Docs",
            "Docs",
            &["docs/new"],
            false,
            Ok(&["Added Docs/new"]),
        ),
        (
            "Docs",
            "Docs",
            &["docs/Sub"],
            false,
            Ok(&["Added Docs/Sub/deep"]),
        ),
        (
            "Docs",
            "Docs",
            &["DOCS/sub/deep"],
            false,
            Ok(&["Added Docs/Sub/deep"]),
        ),
        ("Docs", "Docs", &["docs/k.o"], true, Ok(&["Added Docs/k.o"])),
        (
            "Docs",
            "Docs",
            &["fresh/two/two"],
            false,
            Ok(&["Added Fresh/Two/two"]),
        ),
        (
            "Docs",
            "docs",
            &["Docs/new"],
            false,
            Ok(&["Added Docs/new"]),
        ),
        (
            "Docs",
            "docs",
            &["docs/new"],
            false,
            Ok(&["Added Docs/new"]),
        ),
        (
            "Docs",
            "docs",
            &["docs"],
            false,
            Ok(&["Added Docs/Sub/deep", "Added Docs/new"]),
        ),
        (
            "Docs",
            "docs",
            &["Docs"],
            false,
            Ok(&["Added Docs/Sub/deep", "Added Docs/new"]),
        ),
        (
            "Docs",
            "Docs",
            &["docs/new", "a.txt"],
            false,
            Ok(&["Added Docs/new", "Modified a.txt"]),
        ),
        (
            "Docs",
            "Docs",
            &["a.txt", "docs/new"],
            false,
            Ok(&["Added Docs/new", "Modified a.txt"]),
        ),
        ("Docs", "Docs", &["empty"], false, Ok(&[])),
        ("Docs", "Docs", &["objs"], false, Ok(&[])),
        ("Docs", "Docs", &["EMPTY"], false, Err("is empty here")),
        ("Docs", "Docs", &["docs"], false, Err("is Docs here")),
        (
            "Docs",
            "Docs",
            &["docs", "a.txt"],
            false,
            Err("is Docs here"),
        ),
        (
            "Docs",
            "Docs",
            &["docs/NEW"],
            false,
            Err("is Docs/new here"),
        ),
        (
            "Docs",
            "Docs",
            &["docs/sub"],
            false,
            Err("is Docs/Sub here"),
        ),
        // with its slash it is a folder, and all that is new in it is taken in, or nothing where there is none
        (
            "Docs",
            "Docs",
            &["docs/"],
            false,
            Ok(&["Added Docs/Sub/deep", "Added Docs/new"]),
        ),
        (
            "Docs",
            "Docs",
            &["DOCS/sub/", "a.txt"],
            false,
            Ok(&["Added Docs/Sub/deep", "Modified a.txt"]),
        ),
        (
            "Docs",
            "docs",
            &["DOCS/"],
            false,
            Ok(&["Added Docs/Sub/deep", "Added Docs/new"]),
        ),
        (
            "Docs",
            "Docs",
            &["fresh/"],
            false,
            Ok(&["Added Fresh/Two/two"]),
        ),
        ("Docs", "Docs", &["EMPTY/"], false, Ok(&[])),
        ("Docs", "Docs", &["OBJS/"], false, Ok(&[])),
        ("Docs", "Docs", &["DIR/"], false, Ok(&[])),
        (
            "Docs",
            "Docs",
            &["A.TXT/"],
            false,
            Err("did not match any files"),
        ),
        (
            "Docs",
            "Docs",
            &["a.txt/"],
            false,
            Err("did not match any files"),
        ),
        ("Docs", "Docs", &["fresh"], false, Err("is Fresh here")),
        ("Docs", "Docs", &["new.txt"], false, Err("is New.txt here")),
        ("Docs", "Docs", &["A.TXT"], false, Err("is a.txt here")),
        (
            "Docs",
            "Docs",
            &["docs/x"],
            false,
            Err("is Docs/x in the index"),
        ),
        (
            "Docs",
            "docs",
            &["docs/x"],
            false,
            Err("is Docs/x in the index"),
        ),
        ("Docs", "Docs", &["docs/k.o"], false, Err("ignored")),
    ];
    for (index, disk, add, force, want) in rows {
        let (_dir, repo) = made(index, disk);
        let done = staging(&repo, add, *force).1;
        let mut staged = staged(&repo);
        staged.sort();
        match want {
            Ok(files) => {
                done.unwrap_or_else(|why| panic!("{add:?}: {why}"));
                assert_eq!(staged, *files, "{add:?}");
            }
            Err(name) => {
                let why = done.expect_err(&format!("{add:?} with {staged:?}"));
                assert!(why.contains(name), "{add:?}: {why}");
                assert_eq!(staged, [""; 0], "{add:?}");
            }
        }
    }
}

/// With its slash a name is a folder's: the files that stood in one whose place a file has are gone, and that file is not named.
#[test]
fn a_name_with_its_slash_is_no_file_s() {
    let (dir, repo) = forked();
    std::fs::remove_dir_all(dir.path().join("dir")).unwrap();
    repo.write("dir", MINE).write("a.txt", MINE);
    staging(&repo, &["dir/"], false).1.unwrap();
    assert_eq!(staged(&repo), ["Deleted dir/one", "Deleted dir/two"]);
    for path in ["a.txt/", "A.TXT/", "DIR/"] {
        let why = staging(&repo, &[path], false).1.unwrap_err();
        assert!(why.contains("did not match any files"), "{why}");
    }
}

/// An entry in another case than its file is not gone, whatever `core.ignorecase` says: git asks the disk for each, and an
/// edit is staged by the name of the entry, with no second one.
#[test]
fn a_file_in_another_case_is_neither_deleted_nor_a_second_one() {
    let names = [
        ("a.txt", "A.txt"),
        ("dir/one", "Dir/one"),
        ("\u{c9}t\u{e9}", "\u{e9}t\u{e9}"),
    ];
    for said in ["false", "true"] {
        for ((path, disk), edited) in names
            .iter()
            .flat_map(|names| [(names, false), (names, true)])
        {
            for all in [false, true] {
                let (dir, repo) = forked();
                if !folds(&repo) {
                    return;
                }
                repo.write(path, "ours\n").stage(&[path]);
                repo.commit("with it");
                repo.config(&format!("[core]\n\tignorecase = {said}\n"));
                let (from, to) = (path.split('/').next(), disk.split('/').next());
                for (from, to) in [(from.unwrap(), "between"), ("between", to.unwrap())] {
                    std::fs::rename(dir.path().join(from), dir.path().join(to)).unwrap();
                }
                if edited {
                    repo.write(disk, MINE);
                }
                let what = Staging {
                    add: if all {
                        Vec::new()
                    } else {
                        vec![path.to_string()]
                    },
                    all,
                    ..Staging::default()
                };
                (Gix::default().stage(&place(&repo), &what)).unwrap();
                let want = if edited {
                    format!("Modified {path}")
                } else {
                    String::new()
                };
                assert_eq!(staged(&repo).concat(), want, "{path}, {said}, all: {all}");
            }
        }
    }
}

/// A file the disk gives for its own name is never recorded as deleted, though a folder on the way to it cannot be listed: git
/// asks for the names it holds, and lists nothing. Where the folder cannot be entered either nobody knows, and the verb says so.
#[cfg(unix)]
#[test]
fn a_file_in_a_folder_nobody_may_list_is_not_a_deleted_one() {
    use std::os::unix::fs::PermissionsExt as _;
    const VERBS: [&str; 4] = ["add it", "add -A", "commit -a", "commit -- it"];
    let mode = |dir: &std::path::Path, bits| {
        let bits = std::fs::Permissions::from_mode(bits);
        std::fs::set_permissions(dir.join("p"), bits).unwrap();
    };
    let mut wrong = Vec::new();
    for (said, path) in ["false", "true"]
        .iter()
        .flat_map(|said| [(said, "p/held"), (said, "p/q/r")])
    {
        for state in [
            "edited",
            "touched",
            "as it was",
            "gone",
            "edited, in another case",
        ] {
            for (verb, bits) in VERBS.iter().flat_map(|verb| [(verb, 0o311), (verb, 0)]) {
                let (dir, repo) = forked();
                repo.write("p/held", "ours\n").write("p/q/r", "ours\n");
                repo.commit_all("with them");
                let cased = state.ends_with("case");
                if cased && !folds(&repo) {
                    continue;
                }
                repo.config(&format!("[core]\n\tignorecase = {said}\n"));
                let edited = state.starts_with("edited");
                match state {
                    "gone" => _ = repo.delete(path),
                    "touched" => _ = repo.write(path, "ours\n"),
                    _ if edited => _ = repo.write(path, MINE),
                    _ => {}
                }
                if cased {
                    let (dir, name) = (dir.path().join(path), path.rsplit('/').next().unwrap());
                    std::fs::rename(&dir, dir.with_file_name(name.to_uppercase())).unwrap();
                }
                mode(dir.path(), bits);
                if std::fs::read_dir(dir.path().join("p")).is_ok() {
                    mode(dir.path(), 0o755);
                    return; // an administrator lists all
                }
                let all = Staging {
                    add: match *verb {
                        "add it" => vec![path.into()],
                        "add -A" => vec!["*".into()],
                        _ => Vec::new(),
                    },
                    all: *verb == "commit -a",
                    ..Staging::default()
                };
                let done = match *verb {
                    "commit -- it" => {
                        let only = [path.to_string()];
                        commit_only(&place(&repo), "c\n", &only, &Recording::default()).map(drop)
                    }
                    _ => Gix::default().stage(&place(&repo), &all),
                };
                mode(dir.path(), 0o755);
                let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
                let blobs = git2::Repository::open(dir.path()).unwrap();
                let text = |path: &str| {
                    let entry = index.get_path(std::path::Path::new(path), 0)?;
                    let blob = blobs.find_blob(entry.id).unwrap();
                    Some(String::from_utf8(blob.content().to_vec()).unwrap())
                };
                let (now, other) = (
                    text(path),
                    if path == "p/held" { "p/q/r" } else { "p/held" },
                );
                let want = match (bits, state) {
                    (0, _) => Some("ours\n"),
                    (_, "gone") => None,
                    _ if edited => Some(MINE),
                    _ => Some("ours\n"),
                };
                // a commit of a file that is as it was has nothing in it
                let refused = bits == 0 || *verb == "commit -- it" && want == Some("ours\n");
                let says = done.as_ref().err().map_or("", |why| why.0.as_str());
                let named = bits != 0 || says.contains("p/");
                if now.as_deref() != want
                    || text(other).is_none()
                    || done.is_err() != refused
                    || !named
                {
                    wrong.push(format!(
                        "{said}, {path}, {state}, {verb}, {bits:o}: {now:?} {done:?}"
                    ));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// And is one that a stash takes and a restore writes again, whether the folder can be listed or not.
#[cfg(unix)]
#[test]
fn a_file_in_a_folder_nobody_may_list_is_put_back_by_its_name() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut wrong = Vec::new();
    for said in ["false", "true"] {
        for path in ["p/held", "p/q/r"] {
            for verb in ["stash push", "restore it"] {
                let (dir, repo) = forked();
                repo.write("p/held", "ours\n").write("p/q/r", "ours\n");
                repo.commit_all("with them");
                repo.config(&format!("[core]\n\tignorecase = {said}\n"));
                repo.write(path, MINE);
                let mode = |bits| {
                    let bits = std::fs::Permissions::from_mode(bits);
                    std::fs::set_permissions(dir.path().join("p"), bits).unwrap();
                };
                mode(0o311);
                let done = match verb {
                    "stash push" => Gix::default()
                        .stash_push(&place(&repo), None, false)
                        .map(drop),
                    _ => {
                        Gix::default().restore(&place(&repo), &[path.into()], &Restoring::default())
                    }
                };
                mode(0o755);
                let now = std::fs::read_to_string(dir.path().join(path)).unwrap();
                let git = git2::Repository::open(dir.path()).unwrap();
                let kept = git.revparse_single(&format!("refs/stash:{path}"));
                let kept = kept
                    .ok()
                    .map(|kept| kept.as_blob().unwrap().content().to_vec());
                let want = (verb == "stash push").then(|| MINE.as_bytes().to_vec());
                if now != "ours\n" || kept != want || done.is_err() {
                    wrong.push(format!("{said}, {path}, {verb}: {now:?} {done:?}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Many of them in one folder cost what as many cost whose names are the index's: the folder is read once, not for each.
#[test]
fn a_folder_the_disk_spells_another_way_is_read_once() {
    let taken = |disk: &str| {
        let (dir, repo) = forked();
        for n in 0..3000 {
            repo.write(&format!("Docs/{n}"), "ours\n");
        }
        repo.commit_all("many");
        let folds = folds(&repo);
        repo.config("[core]\n\tignorecase = false\n");
        for (from, to) in [("Docs", "between"), ("between", disk)] {
            std::fs::rename(dir.path().join(from), dir.path().join(to)).unwrap();
        }
        let every = Staging {
            all: true,
            ..Staging::default()
        };
        // the quickest of three, whatever else this machine does
        let once = |_| {
            let started = std::time::Instant::now();
            Gix::default().stage(&place(&repo), &every).unwrap();
            started.elapsed()
        };
        let took = (0..3).map(once).min().unwrap();
        assert!(!folds || staged(&repo).is_empty());
        (took, folds)
    };
    let ((same, folds), (other, _)) = (taken("Docs"), taken("docs"));
    // for each file it was more than ten times as long
    assert!(!folds || other < same * 5, "{other:?} against {same:?}");
}

/// A stash takes the file of such an entry for an untracked one, as git, and then puts it back as the entry has it.
#[test]
fn a_stash_leaves_no_entry_without_its_file_where_case_is_said_to_count() {
    let names = [("a.txt", "A.txt"), ("\u{c9}t\u{e9}", "\u{e9}t\u{e9}")];
    for ((path, disk), edited) in names
        .iter()
        .flat_map(|names| [(names, false), (names, true)])
    {
        let (dir, repo) = forked();
        if !folds(&repo) {
            return;
        }
        repo.write(path, "ours\n").stage(&[path]);
        repo.commit("with it");
        repo.config("[core]\n\tignorecase = false\n");
        for (from, to) in [(*path, "between"), ("between", *disk)] {
            std::fs::rename(dir.path().join(from), dir.path().join(to)).unwrap();
        }
        if edited {
            repo.write(disk, MINE);
        }
        let git = Gix::default();
        let made = git.stash_push(&place(&repo), None, true).unwrap();
        assert!(made.is_some());
        let now = std::fs::read(dir.path().join(path));
        assert_eq!(now.ok().as_deref(), Some(&b"ours\n"[..]), "{path}");
        assert_eq!(staged(&repo), [""; 0]);
    }
}

/// The disk takes two names for one and `core.ignorecase` says it does not: no second entry is made for a file by a last name
/// typed in another case. As in git, the folders on the way to it are named as they are typed.
#[test]
fn a_name_in_another_case_makes_no_second_entry_where_case_is_said_to_count() {
    let made = |disk: &str| {
        let (dir, repo) = forked();
        repo.write("Docs/x", "x\n").stage(&["Docs/x"]);
        repo.commit("with a folder");
        for (from, to) in [("Docs", "between"), ("between", disk)] {
            std::fs::rename(dir.path().join(from), dir.path().join(to)).unwrap();
        }
        repo.write(&format!("{disk}/new"), "new\n")
            .write("New.txt", "new\n")
            .write("a.txt", MINE);
        let folds = folds(&repo);
        repo.config("[core]\n\tignorecase = false\n");
        (dir, repo, folds)
    };
    // (the folder on the disk, what is typed, what is staged or the name it says)
    type Row<'r> = (&'r str, &'r str, Result<&'r [&'r str], &'r str>);
    let rows: &[Row] = &[
        ("Docs", "A.TXT", Err("is a.txt here")),
        ("Docs", "new.txt", Err("is New.txt here")),
        ("Docs", "docs", Err("is Docs here")),
        ("Docs", "Docs/NEW", Err("is Docs/new here")),
        ("Docs", "Docs/X", Err("is Docs/x here")),
        ("docs", "DOCS", Err("is docs here")),
        ("Docs", "a.txt", Ok(&["Modified a.txt"])),
        ("Docs", "New.txt", Ok(&["Added New.txt"])),
        ("Docs", "Docs", Ok(&["Added Docs/new"])),
        ("Docs", "Docs/new", Ok(&["Added Docs/new"])),
        ("Docs", "docs/new", Ok(&["Added docs/new"])),
        ("Docs", "docs/", Ok(&["Added docs/new", "Added docs/x"])),
        ("docs", "docs/new", Ok(&["Added docs/new"])),
        // a file the disk has by another name than the index is there
        ("docs", "Docs/x", Ok(&[])),
        ("docs", "Docs", Ok(&[])),
        ("docs", "Docs/", Ok(&["Added Docs/new"])),
    ];
    for (disk, add, want) in rows {
        let (_dir, repo, folds) = made(disk);
        if !folds {
            return;
        }
        let done = staging(&repo, &[*add], false).1;
        let mut staged = staged(&repo);
        staged.sort();
        match want {
            Ok(files) => {
                done.unwrap_or_else(|why| panic!("{add}: {why}"));
                assert_eq!(staged, *files, "{add}");
            }
            Err(name) => {
                let why = done.expect_err(&format!("{add} with {staged:?}"));
                assert!(why.contains(name), "{add}: {why}");
                assert_eq!(staged, [""; 0], "{add}");
            }
        }
    }
}

/// What is to leave the index and is not in it is said, as `git rm` says it, and nothing is staged beside it.
#[test]
fn a_path_the_index_has_not_is_not_taken_out_of_it() {
    let (_dir, repo) = forked();
    repo.write("a.txt", MINE).write("new", "new\n");
    let taken = |remove: &str, add: &str| {
        let staging = Staging {
            add: vec![add.into()],
            remove: vec![remove.into()],
            ..Staging::default()
        };
        Gix::default().stage(&place(&repo), &staging)
    };
    for other in ["nothing", "A.TXT"] {
        let why = taken(other, "a.txt").unwrap_err();
        assert!(why.0.contains("did not match any files"), "{why}");
        assert_eq!(staged(&repo), [""; 0], "{other}");
    }
    taken("new", "new").unwrap();
    assert_eq!(staged(&repo), [""; 0]);
    // nor is one whose deletion is staged by now unknown
    for _ in 0..2 {
        taken("b.txt", "a.txt").unwrap();
        assert_eq!(staged(&repo), ["Modified a.txt", "Deleted b.txt"]);
    }
}
