//! A folder with a `.git` in the worktree: whether it is a repository of its own, and how `git add` stages one.

use std::path::Path;

use specforge_effects::git::{Git, Staging};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::staged;
use super::place;
use super::typed::ends;
use super::written::folds;

fn paths(repo: &Repo) -> Vec<String> {
    let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
    (index.iter())
        .map(|entry| String::from_utf8(entry.path).unwrap())
        .collect()
}

/// A repository of its own in the worktree is staged as the commit it is at, as in git; one with no commit is refused by
/// its name, and nothing is staged.
#[test]
fn a_repository_in_the_worktree_is_staged_as_the_commit_it_is_at() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a\n").commit_all("first");
    let inner = Repo::init(&dir.path().join("sub"));
    inner.write("f.txt", "f\n");
    repo.write("new.txt", "n\n");
    let place = place(&repo);
    let every = Staging {
        add: vec!["*".into()],
        ..Staging::default()
    };
    let refused = Gix::default().stage(&place, &every).unwrap_err();
    assert!(
        refused.0.contains("sub, a repository of its own"),
        "{refused:?}"
    );
    assert_eq!(paths(&repo), ["a.txt"]);

    let at = inner.commit_all("inner");
    Gix::default().stage(&place, &every).unwrap();
    assert_eq!(paths(&repo), ["a.txt", "new.txt", "sub"]);
    let entry = |path: &str| {
        let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
        let entry = index.get_path(std::path::Path::new(path), 0).unwrap();
        (entry.mode, entry.id.to_string())
    };
    assert_eq!(entry("sub"), (0o160_000, at.to_string()));
    // Its next commit is staged over the last one, and with nothing new nothing changes.
    inner.write("f.txt", "g\n");
    let next = inner.commit_all("again");
    Gix::default().stage(&place, &every).unwrap();
    assert_eq!(entry("sub").1, next.to_string());
}

/// A `.git` in the folder `at`: what it is, how it is made, and whether git takes it for a repository's.
type Dot = (&'static str, fn(&Path), bool);

fn inner(at: &Path) -> Repo {
    let inner = Repo::init(at);
    inner.write("own", "own\n").stage(&["own"]);
    inner.commit("inner");
    inner
}

/// A repository in `at` without `part`.
fn without(at: &Path, part: &str) {
    let part = inner(at).git_dir().join(part);
    match part.is_dir() {
        true => std::fs::remove_dir_all(part).unwrap(),
        false => std::fs::remove_file(part).unwrap(),
    }
}

/// The git directory of a repository in `at` out of it, where it is returned.
fn moved(at: &Path) -> std::path::PathBuf {
    let to = at.parent().unwrap().join(".git/of-p");
    std::fs::rename(inner(at).git_dir(), &to).unwrap();
    to
}

const DOTS: &[Dot] = &[
    ("none", |_| {}, false),
    (
        "an empty folder",
        |at| std::fs::create_dir(at.join(".git")).unwrap(),
        false,
    ),
    (
        "a folder with a file",
        |at| {
            std::fs::create_dir(at.join(".git")).unwrap();
            std::fs::write(at.join(".git/x"), "x\n").unwrap();
        },
        false,
    ),
    (
        "an empty file",
        |at| std::fs::write(at.join(".git"), "").unwrap(),
        false,
    ),
    (
        "a file of no sense",
        |at| std::fs::write(at.join(".git"), "x\n").unwrap(),
        false,
    ),
    (
        "a file that names none",
        |at| std::fs::write(at.join(".git"), "gitdir: ../gone\n").unwrap(),
        false,
    ),
    (
        "a file that names one",
        |at| {
            moved(at);
            std::fs::write(at.join(".git"), "gitdir: ../.git/of-p\n").unwrap();
        },
        true,
    ),
    ("a repository", |at| drop(inner(at)), true),
    (
        "a worktree of this one",
        |at| {
            let made = at.with_file_name("w");
            let repo = git2::Repository::open(at.parent().unwrap()).unwrap();
            repo.worktree("w", &made, None).unwrap();
            std::fs::rename(made.join(".git"), at.join(".git")).unwrap();
            std::fs::remove_dir_all(made).unwrap();
        },
        true,
    ),
    ("one without HEAD", |at| without(at, "HEAD"), false),
    ("one without objects", |at| without(at, "objects"), false),
    ("one without refs", |at| without(at, "refs"), false),
    (
        "one whose HEAD is of no sense",
        |at| std::fs::write(inner(at).git_dir().join("HEAD"), "x\n").unwrap(),
        false,
    ),
    (
        "one whose HEAD names no reference",
        |at| std::fs::write(inner(at).git_dir().join("HEAD"), "ref: x\n").unwrap(),
        false,
    ),
    (
        "one at a commit alone",
        |at| {
            let inner = inner(at);
            std::fs::write(inner.git_dir().join("HEAD"), inner.sha("HEAD")).unwrap();
        },
        true,
    ),
    #[cfg(unix)]
    (
        "one whose HEAD is a link to its branch",
        |at| headed(at, "refs/heads/main", &[]),
        true,
    ),
    #[cfg(unix)]
    (
        "one whose HEAD is a link to a file that names it",
        |at| headed(at, "other", &[("other", "ref: refs/heads/main\n")]),
        false,
    ),
    #[cfg(unix)]
    (
        "one whose HEAD is a link out of refs",
        |at| headed(at, "./refs/heads/main", &[]),
        false,
    ),
    #[cfg(unix)]
    (
        "one whose HEAD is a link to a whole path",
        |at| {
            let branch = at.join(".git/refs/heads/main");
            headed(at, branch.to_str().unwrap(), &[]);
        },
        false,
    ),
    #[cfg(unix)]
    (
        "one whose HEAD is a link to a link",
        |at| {
            headed(at, "two", &[]);
            std::os::unix::fs::symlink("refs/heads/main", at.join(".git/two")).unwrap();
        },
        false,
    ),
    #[cfg(unix)]
    (
        "one whose HEAD is a link to nothing",
        |at| headed(at, "gone", &[]),
        false,
    ),
    #[cfg(unix)]
    (
        "a link to nothing",
        |at| std::os::unix::fs::symlink("gone", at.join(".git")).unwrap(),
        false,
    ),
    #[cfg(unix)]
    (
        "a link to one",
        |at| std::os::unix::fs::symlink(moved(at), at.join(".git")).unwrap(),
        true,
    ),
    #[cfg(unix)]
    ("a pipe", |at| pipe(&at.join(".git")), false),
    #[cfg(unix)]
    (
        "one whose HEAD is a pipe",
        |at| {
            without(at, "HEAD");
            pipe(&at.join(".git/HEAD"));
        },
        false,
    ),
];

/// A repository in `at` whose HEAD is a link to `to`, the old form, and `files` in its git directory.
#[cfg(unix)]
fn headed(at: &Path, to: &str, files: &[(&str, &str)]) {
    let git_dir = inner(at).git_dir();
    for (name, text) in files {
        std::fs::write(git_dir.join(name), text).unwrap();
    }
    std::fs::remove_file(git_dir.join("HEAD")).unwrap();
    std::os::unix::fs::symlink(to, git_dir.join("HEAD")).unwrap();
}

#[cfg(unix)]
fn pipe(at: &Path) {
    let made = std::process::Command::new("/usr/bin/mkfifo")
        .arg(at)
        .status();
    assert!(made.unwrap().success());
}

/// What the index holds of the folder `p`.
const HOLDS: [&str; 5] = [
    "nothing",
    "a file",
    "a file that is gone",
    "a commit",
    "p, a file",
];

/// The repository, `p` in it with two new files and `dot`.
fn with(dot: &Dot, holds: &str) -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    let p = dir.path().join("p");
    repo.write("keep", "keep\n");
    let held: &[&str] = match holds {
        "a file" => &["keep", "p/held"],
        "a file that is gone" => &["keep", "p/gone"],
        "p, a file" => &["keep", "p"],
        _ => &["keep"],
    };
    for path in &held[1..] {
        repo.write(path, "held\n");
    }
    repo.stage(held);
    let first = repo.commit("first");
    match holds {
        "a file that is gone" => _ = repo.delete("p/gone"),
        "p, a file" => _ = repo.delete("p"),
        _ => {}
    }
    repo.write("p/new", "new\n").write("p/q/r", "r\n");
    (dot.1)(&p);
    if holds == "a commit" {
        // where the repository in `p` is, or what a clone has that has not fetched it
        let inner = git2::Repository::open(&p).ok();
        let at = inner.and_then(|repo| repo.head().ok()?.target());
        repo.gitlink("p", &at.map_or(first, |at| at.to_string()));
        repo.commit("with p");
    }
    (dir, repo)
}

/// The index, a commit of another repository with its mark.
fn held(repo: &Repo) -> Vec<String> {
    let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
    (index.iter())
        .map(|entry| {
            let mark = if entry.mode == 0o160_000 {
                " (a commit)"
            } else {
                ""
            };
            String::from_utf8(entry.path).unwrap() + mark
        })
        .collect()
}

/// git's rule, for a listing and for a path typed alike: the index holds a commit there or, where it holds no file under it, its
/// `.git` is a repository's. Such a folder is one entry, which nothing in it replaces; any other is a folder.
#[test]
fn a_folder_is_a_repository_of_its_own_as_git_answers() {
    let mut wrong = Vec::new();
    for dot in DOTS {
        for holds in HOLDS {
            let own = match holds {
                "a commit" => true,
                "nothing" | "p, a file" => dot.2,
                _ => false,
            };
            for add in ["p", "*", "p/new"] {
                let (_dir, repo) = with(dot, holds);
                let was = held(&repo);
                let (at, every) = (
                    place(&repo),
                    Staging {
                        add: vec![add.into()],
                        ..Staging::default()
                    },
                );
                let done = ends(move || Gix::default().stage(&at, &every).map_err(|e| e.0));
                let (now, one) = (held(&repo), add == "p/new");
                let mut want: Vec<String> = match (own, one) {
                    (true, true) => was.clone(),
                    (true, false) => vec!["keep".into(), "p (a commit)".into()],
                    (false, _) => {
                        let took = match add {
                            "p/new" => &["p/new"][..],
                            _ if repo.dir().join("p/own").exists() => &["p/new", "p/own", "p/q/r"],
                            _ => &["p/new", "p/q/r"],
                        };
                        let gone = |path: &String| (path == "p") || path == "p/gone" && !one;
                        let kept = was.iter().filter(|path| !gone(path)).cloned();
                        kept.chain(took.iter().map(ToString::to_string)).collect()
                    }
                };
                want.sort();
                let refused = done
                    .as_ref()
                    .is_err_and(|why| why.contains("a repository of its own"));
                // git refuses a commit's folder whose `.git` is no repository's
                let foul = holds == "a commit" && !dot.2 && dot.0 != "none";
                if now != want || !foul && refused != (own && one) {
                    wrong.push(format!("{}, {holds}, add {add}: {now:?} {done:?}", dot.0));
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

/// Where HEAD is a link to a branch that has no file of its own, packed or without a commit, libgit2 opens no repository: `add`
/// refuses it by its name, and neither that nor a stash takes a file of it.
#[cfg(unix)]
#[test]
fn a_repository_whose_head_is_a_link_to_no_file_keeps_its_files() {
    let kinds: [Dot; 3] = [
        (
            "packed",
            |at| {
                headed(at, "refs/heads/main", &[]);
                let git_dir = at.join(".git");
                let of = std::fs::read_to_string(git_dir.join("refs/heads/main")).unwrap();
                let packed = format!("{} refs/heads/main\n", of.trim_end());
                std::fs::write(git_dir.join("packed-refs"), packed).unwrap();
                std::fs::remove_file(git_dir.join("refs/heads/main")).unwrap();
            },
            true,
        ),
        (
            "without a commit",
            |at| headed(at, "refs/heads/nobody", &[]),
            true,
        ),
        (
            "out of its folder",
            |at| {
                headed(at, "refs/heads/nobody", &[]);
                let away = at.with_file_name(".git").join("of-p");
                std::fs::rename(at.join(".git"), away).unwrap();
                std::fs::write(at.join(".git"), "gitdir: ../.git/of-p\n").unwrap();
            },
            true,
        ),
    ];
    for kind in &kinds {
        for add in ["p", "p/", "*", "p/new"] {
            let (_dir, repo) = with(kind, "nothing");
            let every = Staging {
                add: vec![add.into()],
                ..Staging::default()
            };
            let refused = Gix::default().stage(&place(&repo), &every).unwrap_err();
            assert!(refused.0.contains("a repository of its own"), "{refused:?}");
            assert_eq!(held(&repo), ["keep"], "{}, {add}", kind.0);
        }
        let (dir, repo) = with(kind, "nothing");
        repo.write("keep", "edited\n");
        let git = Gix::default();
        git.stash_push(&place(&repo), None, true).unwrap();
        for left in ["p/new", "p/own"] {
            assert!(dir.path().join(left).exists(), "{}, {left}", kind.0);
        }
    }
}

/// One typed in another case, with its slash, is staged by the name it has; one the index has is said by it, where a folder
/// that has nothing new is not.
#[test]
fn a_repository_typed_in_another_case_is_staged_or_named() {
    let repository = DOTS.iter().find(|dot| dot.0 == "a repository").unwrap();
    for (holds, now) in [("nothing", "Added p"), ("a commit", "")] {
        let (_dir, repo) = with(repository, holds);
        if !folds(repo.write("a.txt", "a\n")) {
            return;
        }
        let add = Staging {
            add: vec!["P/".into()],
            ..Staging::default()
        };
        let done = Gix::default().stage(&place(&repo), &add);
        assert_eq!(staged(&repo).concat(), now);
        assert_eq!(done.is_err(), now.is_empty(), "{done:?}");
    }
}

/// The same answer for the untracked files a stash takes.
#[test]
fn a_stash_takes_the_files_of_a_folder_that_is_no_repository() {
    for dot in DOTS {
        for holds in ["nothing", "a file", "a commit"] {
            let (dir, repo) = with(dot, holds);
            let own = holds == "a commit" || holds == "nothing" && dot.2;
            repo.write("keep", "edited\n");
            let at = place(&repo);
            ends(move || Gix::default().stash_push(&at, None, true).map_err(|e| e.0)).unwrap();
            let there = dir.path().join("p/new").exists();
            assert_eq!(there, own, "{}, {holds}", dot.0);
        }
    }
}
