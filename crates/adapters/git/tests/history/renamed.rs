//! A file one side gave another name and both edited, beside what cannot stand at its path in the same merge: as git, it is one
//! file with its marks where it is now, and nothing makes way for the name it had. Every repository here is a throwaway one.

use std::collections::BTreeMap;
use std::path::Path;

use specforge_effects::git::{Git, Merging, Picking, ResetMode, Sha};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;

type Tree = Vec<(&'static str, String)>;

/// A text only its own copies are like.
fn text(tag: &str, end: &str) -> String {
    let middle: String = (0..12).map(|n| format!("{tag} line {n}\n")).collect();
    format!("top\n{middle}{end}\n")
}

/// The two edits of `tag` in one file.
fn marks(tag: &str) -> String {
    format!("marks {tag}")
}

/// (what it is, the ancestor, ours, theirs, what stands after it: a name of its own is told by its `~` alone)
type Case = (&'static str, Tree, Tree, Tree, Tree);

fn cases() -> Vec<Case> {
    let (f, fo, ft) = (text("f", "end"), text("f", "ours"), text("f", "theirs"));
    let (g, go, gt) = (text("g", "end"), text("g", "ours"), text("g", "theirs"));
    let (n, m) = (text("n", "one"), text("m", "two"));
    let of = |files: &[(&'static str, &String)]| -> Tree {
        files
            .iter()
            .map(|(path, text)| (*path, (*text).clone()))
            .collect()
    };
    let (mf, mg, link) = (marks("f"), marks("g"), "->to".to_string());
    vec![
        (
            "ours renamed, their file against our folder",
            of(&[("f", &f)]),
            of(&[("g", &fo), ("n/in", &m)]),
            of(&[("f", &ft), ("n", &n)]),
            of(&[("g", &mf), ("n/in", &m), ("n~", &n)]),
        ),
        (
            "theirs renamed, our file against their folder",
            of(&[("f", &f)]),
            of(&[("f", &fo), ("n", &n)]),
            of(&[("g", &ft), ("n/in", &m)]),
            of(&[("g", &mf), ("n/in", &m), ("n~", &n)]),
        ),
        (
            "renamed into a folder of its name, and a folder",
            of(&[("w", &f)]),
            of(&[("w", &fo), ("n/in", &m)]),
            of(&[("w/in", &ft), ("n", &n)]),
            of(&[("w/in", &mf), ("n/in", &m), ("n~", &n)]),
        ),
        (
            "one renamed by each side, and a folder",
            of(&[("f", &f), ("k", &g)]),
            of(&[("g", &fo), ("k", &go), ("n/in", &m)]),
            of(&[("f", &ft), ("l", &gt), ("n", &n)]),
            of(&[("g", &mf), ("l", &mg), ("n/in", &m), ("n~", &n)]),
        ),
        (
            "renamed and deleted, and a folder",
            of(&[("f", &f)]),
            of(&[("g", &fo), ("n/in", &m)]),
            of(&[("n", &n)]),
            of(&[("g", &fo), ("n/in", &m), ("n~", &n)]),
        ),
        (
            "two of one text, one renamed into a folder of the other's name",
            of(&[("v", &f), ("w", &f)]),
            of(&[("v", &fo), ("w", &fo)]),
            of(&[("w/in", &ft)]),
            of(&[("w/in", &mf), ("w~", &fo)]),
        ),
        (
            "their file where the folder it left was",
            of(&[("d/x", &f)]),
            of(&[("d/x", &fo)]),
            of(&[("e/z", &ft), ("d", &n)]),
            of(&[("d", &n), ("e/z", &mf)]),
        ),
        (
            "our file where the folder it left was",
            of(&[("d/x", &f)]),
            of(&[("e/z", &fo), ("d", &n)]),
            of(&[("d/x", &ft)]),
            of(&[("d", &n), ("e/z", &mf)]),
        ),
        (
            "ours moved up onto the name of its folder",
            of(&[("d/x", &f)]),
            of(&[("d", &fo)]),
            of(&[("d/x", &ft)]),
            of(&[("d", &mf)]),
        ),
        (
            "theirs moved up onto the name of its folder",
            of(&[("d/x", &f)]),
            of(&[("d/x", &fo)]),
            of(&[("d", &ft)]),
            of(&[("d", &mf)]),
        ),
        (
            "our new name is their folder",
            of(&[("f", &f)]),
            of(&[("n", &fo)]),
            of(&[("f", &ft), ("n/in", &m)]),
            of(&[("n/in", &m), ("n~", &mf)]),
        ),
        (
            "their new name is our folder",
            of(&[("f", &f)]),
            of(&[("f", &fo), ("n/in", &m)]),
            of(&[("n", &ft)]),
            of(&[("n/in", &m), ("n~", &mf)]),
        ),
        (
            "our new name is their folder, and another renamed",
            of(&[("f", &f), ("k", &g)]),
            of(&[("n", &fo), ("l", &go)]),
            of(&[("f", &ft), ("n/in", &m), ("k", &gt)]),
            of(&[("l", &mg), ("n/in", &m), ("n~", &mf)]),
        ),
        (
            "our new name is the folder of their new name",
            of(&[("f", &f), ("k", &g)]),
            of(&[("n", &fo), ("k", &go)]),
            of(&[("f", &ft), ("n/in", &gt)]),
            of(&[("n/in", &mg), ("n~", &mf)]),
        ),
        #[cfg(unix)]
        (
            "ours renamed, a file against a link",
            of(&[("f", &f)]),
            of(&[("g", &fo), ("n", &n)]),
            of(&[("f", &ft), ("n", &link)]),
            of(&[("g", &mf), ("n", &link), ("n~", &n)]),
        ),
        #[cfg(unix)]
        (
            "our new name is their link",
            of(&[("f", &f)]),
            of(&[("n", &fo)]),
            of(&[("f", &ft), ("n", &link)]),
            of(&[("n", &link), ("n~", &mf)]),
        ),
        #[cfg(unix)]
        (
            "their link where the folder it left was",
            of(&[("d/x", &f)]),
            of(&[("d/x", &fo)]),
            of(&[("e/z", &ft), ("d", &link)]),
            of(&[("d", &link), ("e/z", &mf)]),
        ),
    ]
}

/// What the worktree has: a link as `->` and where it goes, a file with marks as what has them, a name of its own up to its
/// `~`.
fn stands(top: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut left = vec![top.to_path_buf()];
    while let Some(dir) = left.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let at = entry.unwrap().path();
            if at.ends_with(".git") {
                continue;
            }
            let text = if at.is_symlink() {
                format!("->{}", std::fs::read_link(&at).unwrap().display())
            } else if at.is_dir() {
                left.push(at);
                continue;
            } else {
                std::fs::read_to_string(&at).unwrap()
            };
            let both = |tag| text.contains(&format!("{tag} line 3\n"));
            let text = match ["<<<<<<<", "ours\n", "theirs\n", ">>>>>>>"]
                .iter()
                .all(|part| text.contains(part))
            {
                true if both("f") => marks("f"),
                true => marks("g"),
                false => text,
            };
            let name = at.strip_prefix(top).unwrap().to_str().unwrap();
            let name = name.split_inclusive('~').next().unwrap().to_string();
            assert!(out.insert(name.clone(), text).is_none(), "{name} twice");
        }
    }
    out
}

/// The worktree made of `tree` alone.
fn holds(repo: &Repo, tree: &Tree) {
    for entry in std::fs::read_dir(repo.dir()).unwrap() {
        let at = entry.unwrap().path();
        match at.is_dir() && !at.is_symlink() {
            true if at.ends_with(".git") => {}
            true => std::fs::remove_dir_all(at).unwrap(),
            false => std::fs::remove_file(at).unwrap(),
        }
    }
    repo.write("keep", "keep\n");
    for (path, text) in tree {
        match text.strip_prefix("->") {
            None => _ = repo.write(path, text),
            #[cfg(unix)]
            Some(to) => std::os::unix::fs::symlink(to, repo.dir().join(path)).unwrap(),
            #[cfg(not(unix))]
            Some(_) => unreachable!("no case has a link here"),
        }
    }
}

const VERBS: [&str; 5] = [
    "merge",
    "cherry-pick",
    "cherry-pick -n",
    "revert",
    "stash pop",
];

/// `base`, `ours` and `theirs` brought together by `verb`.
fn together(
    verb: &str,
    (_, base, ours, theirs, _): &Case,
    config: &str,
) -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.config(config);
    let (git, at) = (Gix::default(), place(&repo));
    if verb == "revert" {
        holds(&repo, theirs);
        repo.commit_all("before");
    }
    holds(&repo, base);
    let first = repo.commit_all("first");
    holds(&repo, theirs);
    let mut side = first.clone();
    if verb == "stash pop" {
        repo.stage_all();
        git.stash_push(&at, None, false).unwrap().unwrap();
    } else if verb != "revert" {
        side = repo.commit_all("side work");
        repo.branch("side", &side);
        repo.set_ref("refs/heads/main", &first);
    }
    holds(&repo, ours);
    let ours = Sha::new(repo.commit_all("ours"));
    git.reset(&at, &ours, "main", ResetMode::Hard).unwrap();
    let side = Sha::new(side);
    let merging = Merging {
        message: "m\n".into(),
        name: "side".into(),
        ..Merging::default()
    };
    match verb {
        "merge" => _ = git.merge(&at, &side, &merging).unwrap(),
        "cherry-pick" => _ = git.pick(&at, &side, false, Picking::Recorded).unwrap(),
        "cherry-pick -n" => _ = git.pick(&at, &side, false, Picking::Staged).unwrap(),
        "revert" => _ = git.pick(&at, &side, true, Picking::Recorded).unwrap(),
        _ => _ = git.stash_pop(&at, 0).unwrap_err(),
    }
    (dir, repo)
}

#[test]
fn a_renamed_file_is_one_whatever_stands_beside_it() {
    let mut wrong = Vec::new();
    for case in cases() {
        for verb in VERBS {
            let (dir, _repo) = together(verb, &case, "");
            let mut want: BTreeMap<String, String> = (case.4.iter())
                .map(|(path, text)| ((*path).into(), text.clone()))
                .collect();
            want.insert("keep".into(), "keep\n".into());
            let there = stands(dir.path());
            if there != want {
                wrong.push(format!("{}, {verb}: {:?}", case.0, there.keys()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The renames a merge finds are bounded by a configuration of its own: a search that asks another one finds others.
#[test]
fn the_renames_are_the_ones_the_merge_found() {
    let config = "[diff]\n\trenameLimit = 1\n[merge]\n\trenameLimit = 1000\n";
    let (f, n, m) = (text("f", "end"), text("n", "one"), text("m", "two"));
    let case: Case = (
        "",
        vec![("a", n.clone()), ("b", m.clone()), ("w", f)],
        vec![("a", n), ("b", m), ("w", text("f", "ours"))],
        vec![("w/in", text("f", "theirs"))],
        Vec::new(),
    );
    for verb in VERBS {
        let (dir, _repo) = together(verb, &case, config);
        let there = stands(dir.path());
        assert_eq!(there.get("w/in"), Some(&marks("f")), "{verb}");
        assert_eq!(there.len(), 2, "{verb}: {:?}", there.keys());
    }
}
