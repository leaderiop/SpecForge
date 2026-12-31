//! The names nobody gave a file, made up where two sides of a conflict cannot stand at one path (`<path>~<side>`, then `_0` and
//! on): the disk may have a file of the person's there, which is in no commit whatever an ignore rule says of it.

use std::collections::BTreeMap;
use std::path::Path;

use specforge_common::slashed;
use specforge_effects::git::Git;
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{MINE, read};
use super::place;
use super::renamed::{Case, VERBS, text, together};

/// Every file under `top` but the repository's: a link as where it goes.
fn files(top: &Path) -> BTreeMap<String, String> {
    let (mut folders, mut out) = (vec![top.to_path_buf()], BTreeMap::new());
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let at = entry.unwrap().path();
            let meta = at.symlink_metadata().unwrap();
            if meta.is_dir() {
                if !at.ends_with(".git") {
                    folders.push(at);
                }
                continue;
            }
            let text = match meta.is_symlink() {
                true => format!("->{}", at.read_link().unwrap().display()),
                false => String::from_utf8(std::fs::read(&at).unwrap()).unwrap(),
            };
            let name = slashed(at.strip_prefix(top).unwrap());
            out.insert(name, text);
        }
    }
    out
}

fn conflicts() -> Vec<Case> {
    let [[f, fo, ft], [g, go, gt]] =
        ["f", "g"].map(|tag| ["end", "ours", "theirs"].map(|end| text(tag, end)));
    let (n, m) = (text("n", "one"), text("m", "two"));
    let nul = |text: &String| format!("{text}\0");
    let of = |files: &[(&'static str, &String)]| {
        (files.iter())
            .map(|(path, text)| (*path, (*text).clone()))
            .collect::<Vec<_>>()
    };
    let new = |name, base: &[_], ours: &[_], theirs: &[_]| -> Case {
        (name, of(base), of(ours), of(theirs), Vec::new())
    };
    vec![
        new(
            "two of one name",
            &[("x", &f), ("y", &g)],
            &[("z", &fo), ("y", &go)],
            &[("x", &ft), ("z", &gt)],
        ),
        new(
            "two of one name, one binary",
            &[("x", &nul(&f)), ("y", &g)],
            &[("z", &nul(&fo)), ("y", &go)],
            &[("x", &nul(&ft)), ("z", &gt)],
        ),
        new(
            "two of one name, one removed there",
            &[("x", &f), ("y", &g)],
            &[("z", &fo), ("y", &go)],
            &[("z", &gt)],
        ),
        new("our file", &[], &[("d/n", &n)], &[("d/n/in", &m)]),
        new("their file", &[], &[("n/in", &m)], &[("n", &n)]),
        new(
            "one renamed onto their new one",
            &[("x", &f)],
            &[("z", &fo)],
            &[("x", &ft), ("z", &n)],
        ),
    ]
}

/// What of the person's has the name: (how, whether a rule ignores it, what stands there).
const KINDS: [(&str, bool, &str); 6] = [
    ("a file", false, ""),
    ("a file", true, ""),
    ("a folder", true, "/in"),
    ("a link", true, ""),
    ("in another case", true, ""),
    ("the next number too", true, ""),
];

#[test]
fn a_name_made_up_for_a_side_is_none_the_disk_has() {
    // each verb on a thread of its own: one after the other is over a minute on a slow disk
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let verbs = VERBS.map(|verb| scope.spawn(move || taken_over(verb)));
        (verbs.into_iter())
            .flat_map(|verb| verb.join().unwrap())
            .collect()
    });
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// What `verb` does wrong where a name it would make up is there already.
fn taken_over(verb: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for case in conflicts() {
        let (dir, _repo) = together(verb, &case, "", |_| {});
        let plain = files(dir.path());
        let made: Vec<_> = plain.keys().filter(|name| name.contains('~')).collect();
        assert!(!made.is_empty(), "{}, {verb}: no name was made up", case.0);
        let folding = dir.path().join("KEEP").exists();
        for (kind, ignored, under) in KINDS {
            if kind == "a link" && cfg!(not(unix)) || kind == "in another case" && !folding {
                continue;
            }
            let mut mine: Vec<String> = (made.iter())
                .map(|name| match kind {
                    "in another case" => {
                        let (path, side) = name.split_once('~').unwrap();
                        format!("{path}~{}", side.to_uppercase()).replace("~HEAD", "~head")
                    }
                    _ => format!("{name}{under}"),
                })
                .collect();
            if kind.starts_with("the next") {
                mine.extend(made.iter().map(|name| format!("{name}_0")));
            }
            let put = |repo: &Repo| {
                for name in &mine {
                    repo.write(name, MINE);
                    #[cfg(unix)]
                    if kind == "a link" {
                        repo.delete(name);
                        std::os::unix::fs::symlink(MINE, repo.dir().join(name)).unwrap();
                    }
                }
                if ignored {
                    let rules = repo.git_dir().join("info/exclude");
                    std::fs::create_dir_all(rules.parent().unwrap()).unwrap();
                    std::fs::write(rules, "*~*\n").unwrap();
                }
            };
            let what = format!("{}, {verb}, {kind}, ignored: {ignored}", case.0);
            let told = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let (dir, _repo) = together(verb, &case, "", put);
                files(dir.path())
            }));
            let Ok(mut there) = told else {
                wrong.push(format!("{what}: failed"));
                continue;
            };
            let lost: Vec<_> = (mine.iter())
                .filter(|name| !there.remove(*name).is_some_and(|text| text.contains(MINE)))
                .collect();
            // and each side is somewhere, as where nothing had its name
            let sides = |of: &BTreeMap<String, String>| {
                let mut texts: Vec<_> = of.values().cloned().collect();
                texts.sort();
                texts
            };
            if !lost.is_empty() || sides(&there) != sides(&plain) {
                let names: Vec<_> = there.keys().collect();
                wrong.push(format!("{what}: lost {lost:?}, there {names:?}"));
            }
        }
    }
    wrong
}

/// Nor one an untracked file of the stash itself has, which comes after the sides: as where a file meets a folder, it is refused.
#[test]
fn a_file_of_the_stash_goes_over_no_name_made_up_for_a_side() {
    for name in ["z~Stashed changes", "z~Updated upstream"] {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::init(dir.path());
        let (git, at) = (Gix::default(), place(&repo));
        repo.write("x", text("f", "end"))
            .write("y", text("g", "end"))
            .commit_all("first");
        repo.delete("y")
            .write("x", text("f", "theirs"))
            .write("z", text("g", "theirs"))
            .stage_all();
        repo.write(name, MINE);
        git.stash_push(&at, None, true).unwrap().unwrap();
        repo.delete("x")
            .write("z", text("f", "ours"))
            .write("y", text("g", "ours"))
            .commit_all("ours");
        let refused = git.stash_pop(&at, 0).unwrap_err();
        let there = |path: &str| read(&dir.path().join(path));
        assert!(refused.0.contains(name), "{refused}");
        assert_eq!(there("z"), Some(text("f", "ours")), "{name}");
        assert_eq!(there("y"), Some(text("g", "ours")), "{name}");
        assert_eq!(there(name), None);
        assert_eq!(git.stashes(&at).unwrap().len(), 1);
    }
}
