//! What a path a person types to stage comes to: the files it takes in, or a refusal that says why there is none. It is never
//! passed over without a word. Every repository here is a throwaway one.

use specforge_effects::git::{Git, Staging};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{MINE, commit, forked, staged};
use super::place;

/// `verb` over in a while, or the test ends: a pipe that is opened waits for who writes to it.
fn ends<T: Send + 'static>(verb: impl FnOnce() -> T + Send + 'static) -> T {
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
