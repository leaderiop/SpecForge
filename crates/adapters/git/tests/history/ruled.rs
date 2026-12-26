//! Whose attributes a file is written by, as git takes them: those a verb brings hold for every file it writes. Every
//! repository here is a throwaway one, since these verbs delete files.

use std::path::Path;

use specforge_effects::git::{
    Git, GitPlace, Merging, Picking, ResetMode, Restoring, Sha, Staging, SwitchTo,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{everything, read, side};
use super::place;

const CRLF: &str = "*.txt text eol=crlf\n";
const OTHER: &str = "*.md text eol=crlf\n";

/// `main` with `ours` at `.gitattributes` when it has one, `side` from it with `theirs` there and every text changed.
fn ruled(ours: Option<&str>, theirs: Option<&str>) -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    let files = |attributes: Option<&str>, text: &str| {
        let _ = std::fs::remove_file(dir.path().join(".gitattributes"));
        for name in ["a.txt", "d/a.txt", "a.md"] {
            repo.write(name, text);
        }
        if let Some(attributes) = attributes {
            repo.write(".gitattributes", attributes);
        }
    };
    files(None, "one\n");
    let first = repo.commit_all("first");
    files(theirs, "theirs\n");
    let side = repo.commit_all("side work");
    repo.branch("side", &side);
    repo.set_ref("refs/heads/main", &first);
    files(ours, "one\n");
    repo.commit_all("ours");
    (dir, repo)
}

fn holds(dir: &Path, path: &str, text: &str, why: &str) {
    assert_eq!(
        read(&dir.join(path)).as_deref(),
        Some(text),
        "{why}: {path}"
    );
}

/// RR24-01: the files put back from a commit are written by the attributes that come back with them.
#[test]
fn restoring_from_a_commit_writes_by_the_attributes_it_brings() {
    for ours in [None, Some(OTHER)] {
        let (dir, repo) = ruled(ours, Some(CRLF));
        let from = Restoring {
            source: Some(side(&repo)),
            ..Restoring::default()
        };
        (Gix::default().restore(&place(&repo), &everything(), &from)).unwrap();
        holds(dir.path(), "a.txt", "theirs\r\n", "restore -s");
        holds(dir.path(), "d/a.txt", "theirs\r\n", "restore -s");
        holds(dir.path(), "a.md", "theirs\n", "restore -s");
        holds(dir.path(), ".gitattributes", CRLF, "restore -s");
    }
}

/// As git, which reads them where the files are: those on the disk come before the index's, and a path that names no
/// attributes brings none.
#[test]
fn restoring_a_file_writes_by_the_attributes_on_the_disk() {
    let (dir, repo) = ruled(Some(OTHER), Some(CRLF));
    repo.write(".gitattributes", "*.txt text eol=crlf\n*.md -text\n");
    let from = Restoring {
        source: Some(side(&repo)),
        ..Restoring::default()
    };
    let named: Vec<String> = ["a.txt", "a.md"].map(Into::into).into();
    (Gix::default().restore(&place(&repo), &named, &from)).unwrap();
    holds(dir.path(), "a.txt", "theirs\r\n", "restore -s a.txt a.md");
    holds(dir.path(), "a.md", "theirs\n", "restore -s a.txt a.md");
    // side has none, so the one on the disk goes, and the index's holds
    let (dir, repo) = ruled(Some(OTHER), None);
    repo.write(".gitattributes", CRLF);
    let from = Restoring {
        source: Some(side(&repo)),
        ..Restoring::default()
    };
    (Gix::default().restore(&place(&repo), &everything(), &from)).unwrap();
    holds(dir.path(), "a.txt", "theirs\n", "restore -s .");
    holds(dir.path(), "a.md", "theirs\r\n", "restore -s .");
    assert!(!dir.path().join(".gitattributes").exists());
}

/// A file named alone is written by the attributes on the disk, whatever the index has: those a person changed there, and
/// did not name, keep the bytes of a file they call binary. With no commit named too, and with the index put back.
#[test]
fn restoring_a_file_alone_reads_the_attributes_a_person_changed() {
    for (from_side, staged) in [(false, false), (true, false), (true, true)] {
        let (dir, repo) = ruled(Some("* text eol=crlf\n"), Some("* text eol=crlf\n"));
        repo.write(".gitattributes", "* text eol=crlf\n*.txt -text\n")
            .write("a.txt", "mine\n");
        let from = Restoring {
            source: from_side.then(|| side(&repo)),
            staged,
            worktree: staged,
            ..Restoring::default()
        };
        (Gix::default().restore(&place(&repo), &["a.txt".into()], &from)).unwrap();
        let text = if from_side { "theirs\n" } else { "one\n" };
        holds(dir.path(), "a.txt", text, "restore a.txt");
    }
}

/// Attributes a person changed and puts back rule nothing: the file is off the disk when the others are written.
#[test]
fn restoring_every_file_writes_by_no_attributes_it_puts_back() {
    let (dir, repo) = ruled(Some("*.txt text eol=lf\n"), None);
    repo.write(
        ".gitattributes",
        "*.txt text eol=crlf\n*.md text eol=crlf\n",
    )
    .write("a.txt", "mine\n")
    .write("a.md", "mine\n")
    .write("d/a.txt", "mine\n");
    (Gix::default().restore(&place(&repo), &everything(), &Restoring::default())).unwrap();
    for path in ["a.txt", "d/a.txt", "a.md"] {
        holds(dir.path(), path, "one\n", "restore .");
    }
    holds(
        dir.path(),
        ".gitattributes",
        "*.txt text eol=lf\n",
        "restore .",
    );
}

/// RR24-01: a stash writes its files by its own attributes, the untracked ones too; untracked attributes are for the
/// untracked files alone.
#[test]
fn a_stash_comes_back_by_the_attributes_it_brings() {
    for tracked in [true, false] {
        let (dir, repo) = ruled(tracked.then_some(OTHER), None);
        repo.write(".gitattributes", CRLF)
            .write("a.txt", "mine\r\n")
            .write("new.txt", "new\r\n");
        let (git, at) = (Gix::default(), place(&repo));
        git.stash_push(&at, None, true).unwrap();
        git.stash_pop(&at, 0).unwrap();
        let why = format!("stash pop, tracked: {tracked}");
        let mine = if tracked { "mine\r\n" } else { "mine\n" };
        holds(dir.path(), "a.txt", mine, &why);
        holds(dir.path(), "new.txt", "new\r\n", &why);
        holds(dir.path(), ".gitattributes", CRLF, &why);
    }
}

/// As git, which writes the untracked files of a stash last, from no index: the attributes that are on the disk by then are
/// theirs, those a person wrote or took off since too, and the index's are not.
#[test]
fn an_untracked_file_comes_back_by_the_attributes_on_the_disk() {
    for since in [
        Some(
            "*.txt -text
# of another length
",
        ),
        None,
    ] {
        let (dir, repo) = ruled(Some(CRLF), None);
        repo.write(
            "new.txt", "new
",
        )
        .write(
            "d/new.txt",
            "new
",
        );
        let (git, at) = (Gix::default(), place(&repo));
        git.stash_push(&at, None, true).unwrap().unwrap();
        match since {
            Some(text) => _ = repo.write(".gitattributes", text),
            None => std::fs::remove_file(dir.path().join(".gitattributes")).unwrap(),
        }
        git.stash_pop(&at, 0).unwrap();
        for path in ["new.txt", "d/new.txt"] {
            holds(
                dir.path(),
                path,
                "new
",
                &format!("stash pop, {since:?}"),
            );
        }
    }
}

/// Attributes that name a program or an encoding for a file refuse it as they would if the index had them, with nothing
/// moved: specforge runs no program for a file, and would write another text.
#[test]
fn attributes_a_verb_brings_refuse_what_specforge_does_not_convert() {
    let from = |repo: &Repo| Restoring {
        source: Some(side(repo)),
        ..Restoring::default()
    };
    for named in ["filter=mask", "working-tree-encoding=UTF-16"] {
        let theirs = format!("*.txt {named}\n");
        for (name, verb) in [("restore -s", 0), ("merge", 1), ("merge, a conflict", 2)] {
            let ours = (verb == 2).then_some(OTHER);
            let (dir, repo) = ruled(ours, Some(&theirs));
            repo.config("[filter \"mask\"]\n\tsmudge = cat\n");
            let (git, at) = (Gix::default(), place(&repo));
            let merging = Merging {
                name: "side".into(),
                ..Merging::default()
            };
            let refused = match verb {
                0 => git.restore(&at, &everything(), &from(&repo)),
                _ => git.merge(&at, &side(&repo), &merging).map(drop),
            };
            let why = refused.unwrap_err().0;
            assert!(why.contains("use git for it"), "{name}: {why}");
            holds(dir.path(), "a.txt", "one\n", name);
            let there = read(&dir.path().join(".gitattributes"));
            assert_eq!(there.as_deref(), ours, "{name}");
        }
    }
}

/// RR24-06: attributes in conflict are read as the conflict leaves them, the lines of both sides; where a side deleted
/// them, the other's.
#[test]
fn attributes_in_conflict_write_the_files_by_the_text_they_are_left_with() {
    type Take = fn(&GitPlace, &Repo);
    let takes: [(&str, Take); 3] = [
        ("merge", |at, repo| {
            let merging = Merging {
                message: "m\n".into(),
                name: "side".into(),
                ..Merging::default()
            };
            Gix::default().merge(at, &side(repo), &merging).unwrap();
        }),
        ("cherry-pick -n", |at, repo| {
            (Gix::default().pick(at, &side(repo), false, Picking::Staged)).unwrap();
        }),
        ("stash pop", |at, repo| {
            let ours = repo.sha("HEAD");
            let first = Sha::new(repo.sha("HEAD^"));
            let git = Gix::default();
            git.reset(at, &first, "main", ResetMode::Hard).unwrap();
            repo.write(".gitattributes", CRLF);
            for name in ["a.txt", "d/a.txt", "a.md"] {
                repo.write(name, "theirs\n");
            }
            repo.stage_all();
            git.stash_push(at, None, false).unwrap().unwrap();
            git.reset(at, &Sha::new(ours), "main", ResetMode::Hard)
                .unwrap();
            git.stash_pop(at, 0).unwrap_err();
        }),
    ];
    for (name, take) in takes {
        let (dir, repo) = ruled(Some(OTHER), Some(CRLF));
        take(&place(&repo), &repo);
        let left = read(&dir.path().join(".gitattributes")).unwrap();
        assert!(left.starts_with("<<<<<<<"), "{name}: {left}");
        assert!(left.contains(CRLF) && left.contains(OTHER), "{name}");
        for path in ["a.txt", "d/a.txt", "a.md"] {
            holds(dir.path(), path, "theirs\r\n", name);
        }
    }
}

/// Attributes nobody may read are none, as in git: the index's rule, no verb that names other files is refused for them, and
/// one that puts them back does. A file nobody may read is a changed one, which a switch does not write over.
#[cfg(unix)]
#[test]
fn a_file_nobody_may_read_refuses_no_verb_that_leaves_it() {
    use std::os::unix::fs::PermissionsExt as _;
    // `side` changes the texts alone
    let shut = |shut: &str| {
        let (dir, repo) = ruled(Some(CRLF), Some(CRLF));
        repo.write("d/.gitattributes", OTHER)
            .write("b", "b\n")
            .stage(&["d/.gitattributes", "b"]);
        let base = repo.commit("ours");
        repo.write("a.txt", "theirs\n").write("d/a.txt", "theirs\n");
        repo.stage(&["a.txt", "d/a.txt"]);
        let side = repo.commit("side work");
        repo.branch("side", &side);
        repo.set_ref("refs/heads/main", &base);
        let hard = ResetMode::Hard;
        (Gix::default().reset(&place(&repo), &Sha::new(base), "main", hard)).unwrap();
        let mode = |mode| std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(dir.path().join(shut), mode(0)).unwrap();
        (dir, repo)
    };
    for path in [".gitattributes", "d/.gitattributes", "b"] {
        let (dir, repo) = shut(path);
        if std::fs::read(dir.path().join(path)).is_ok() {
            return; // an administrator reads all
        }
        let (git, at) = (Gix::default(), place(&repo));
        let restore = |paths: &[&str], from_side: bool| {
            let paths: Vec<String> = paths.iter().map(ToString::to_string).collect();
            let from = Restoring {
                source: from_side.then(|| side(&repo)),
                ..Restoring::default()
            };
            git.restore(&at, &paths, &from).map_err(|e| e.0).unwrap();
        };
        repo.write("a.txt", "mine\n").write("d/a.txt", "mine\n");
        restore(&["a.txt", "d/a.txt"], false);
        holds(dir.path(), "a.txt", "one\r\n", path);
        holds(dir.path(), "d/a.txt", "one\r\n", path);
        restore(&["a.txt", "d/a.txt"], true);
        holds(dir.path(), "a.txt", "theirs\r\n", path);
        restore(&["a.txt", "d/a.txt"], false);
        git.switch(&at, "side", SwitchTo::Existing).unwrap();
        holds(dir.path(), "d/a.txt", "theirs\r\n", path);
        assert!(std::fs::read(dir.path().join(path)).is_err(), "it is left");
        git.switch(&at, "main", SwitchTo::Existing).unwrap();
        repo.write("a.txt", "mine\n");
        let add = Staging {
            add: vec!["a.txt".into()],
            ..Staging::default()
        };
        git.stage(&at, &add).map_err(|e| e.0).unwrap();
        // and it is put back where it is named
        restore(&[path], false);
        assert!(std::fs::read(dir.path().join(path)).is_ok(), "{path}");
    }
    let (dir, repo) = shut("a.txt");
    if std::fs::read(dir.path().join("a.txt")).is_ok() {
        return;
    }
    let refused = Gix::default().switch(&place(&repo), "side", SwitchTo::Existing);
    let why = refused.unwrap_err().0;
    assert!(
        why.contains("a.txt") && why.contains("local changes"),
        "{why}"
    );
}
