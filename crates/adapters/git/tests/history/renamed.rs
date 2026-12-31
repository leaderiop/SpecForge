//! A file one side gave another name and both edited, beside what cannot stand at its path in the same merge: as git, it is one
//! file with its marks where it is now, and nothing makes way for the name it had. Every repository here is a throwaway one.

use std::collections::BTreeMap;
use std::path::Path;

use specforge_common::slashed;
use specforge_effects::git::{Git, Merging, Picking, ResetMode, Sha};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;

pub(super) type Tree = Vec<(&'static str, String)>;

/// A text only its own copies are like.
pub(super) fn text(tag: &str, end: &str) -> String {
    let middle: String = (0..12).map(|n| format!("{tag} line {n}\n")).collect();
    format!("top\n{middle}{end}\n")
}

/// The two edits of `tag` in one file.
fn marks(tag: &str) -> String {
    format!("marks {tag}")
}

/// (what it is, the ancestor, ours, theirs, what stands after it: a name of its own is told by its `~` alone)
pub(super) type Case = (&'static str, Tree, Tree, Tree, Tree);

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

/// `x:` for a file that runs.
fn runs(at: &Path) -> &'static str {
    #[cfg(unix)]
    if std::os::unix::fs::PermissionsExt::mode(&at.metadata().unwrap().permissions()) & 0o100 != 0 {
        return "x:";
    }
    let _ = at;
    ""
}

/// What the worktree has: a link as `->` and where it goes, one that runs with `x:` before its text, a file with marks as what
/// has them, a name of its own up to its `~`, two of one as both.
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
                format!("{}{}", runs(&at), std::fs::read_to_string(&at).unwrap())
            };
            let both = |tag| text.contains(&format!("{tag} line 3\n"));
            let text = match ["<<<<<<<", "ours\n", "theirs\n", ">>>>>>>"]
                .iter()
                .all(|part| text.contains(part))
            {
                true if both("f") => format!("{}{}", runs(&at), marks("f")),
                true => marks("g"),
                false => text,
            };
            let name = slashed(at.strip_prefix(top).unwrap());
            let name = name.split_inclusive('~').next().unwrap().to_string();
            let mut texts = vec![text];
            texts.extend(out.remove(&name));
            texts.sort();
            out.insert(name, texts.join(" and "));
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
        #[cfg(unix)]
        if let Some(text) = text.strip_prefix("x:") {
            repo.write(path, text);
            let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
            std::fs::set_permissions(repo.dir().join(path), mode).unwrap();
            continue;
        }
        match text.strip_prefix("->") {
            None => _ = repo.write(path, text),
            #[cfg(unix)]
            Some(to) => std::os::unix::fs::symlink(to, repo.dir().join(path)).unwrap(),
            #[cfg(not(unix))]
            Some(_) => unreachable!("no case has a link here"),
        }
    }
}

pub(super) const VERBS: [&str; 5] = [
    "merge",
    "cherry-pick",
    "cherry-pick -n",
    "revert",
    "stash pop",
];

/// `base`, `ours` and `theirs` brought together by `verb`, after `mine` put what is in no commit.
pub(super) fn together(
    verb: &str,
    (_, base, ours, theirs, _): &Case,
    config: &str,
    mine: impl FnOnce(&Repo),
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
    mine(&repo);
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

/// Every one of `cases` by each of `verbs`, and what stands after it.
fn hold(cases: &[Case], verbs: &[&str]) {
    let mut wrong = Vec::new();
    for case in cases {
        for verb in verbs {
            let what = format!("{}, {verb}", case.0);
            let told = std::panic::catch_unwind(|| {
                let (dir, _repo) = together(verb, case, "", |_| {});
                stands(dir.path())
            });
            let mut want: BTreeMap<String, String> = (case.4.iter())
                .map(|(path, text)| ((*path).into(), text.clone()))
                .collect();
            want.insert("keep".into(), "keep\n".into());
            match told {
                Ok(there) if there == want => {}
                Ok(there) => {
                    let short = |text: &String| text.chars().take(9).collect::<String>();
                    let there: Vec<_> = there.iter().map(|(p, t)| (p, short(t))).collect();
                    wrong.push(format!("{what}: {there:?}"));
                }
                Err(_) => wrong.push(format!("{what}: failed")),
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

#[test]
fn a_renamed_file_is_one_whatever_stands_beside_it() {
    hold(&cases(), &VERBS);
}

/// What git puts no marks in: (what it is, whether it is so, the ends of the ancestor's text, of ours and of theirs, the
/// attributes).
const KINDS: [(&str, bool, [&str; 3], &str); 12] = [
    ("NUL in all", true, ["\0", "\0", "\0"], ""),
    ("NUL in ours", true, ["", "\0", ""], ""),
    ("NUL in theirs", true, ["", "", "\0"], ""),
    ("NUL in both sides", true, ["", "\0", "\0"], ""),
    ("NUL in the ancestor's", true, ["\0", "", ""], ""),
    ("binary", true, ["", "", ""], "* binary\n"),
    ("-merge", true, ["", "", ""], "* -merge\n"),
    ("merge=binary", true, ["", "", ""], "* merge=binary\n"),
    ("-merge where it is", true, ["", "", ""], "g -merge\n"),
    ("-merge where it was", false, ["", "", ""], "f -merge\n"),
    ("-diff", false, ["", "", ""], "* -diff\n"),
    // libgit2 takes these for binary, git for text
    (
        "bytes that print nothing",
        false,
        ["\u{1}\u{2}\u{3}"; 3],
        "",
    ),
];

/// The three texts of a file, each with its end.
fn sides(ends: [&str; 3]) -> [String; 3] {
    let of = |n: usize| text("f", &format!("{}{}", ends[n], ["end", "ours", "theirs"][n]));
    [of(0), of(1), of(2)]
}

/// Whichever text has what no marks go in, and whoever renamed it.
#[test]
fn a_renamed_file_no_marks_go_in_is_ours_at_its_new_name() {
    let mut cases: Vec<Case> = Vec::new();
    for (_, plain, ends, rules) in KINDS {
        let [f, fo, ft] = sides(ends);
        let left = if plain { fo.clone() } else { marks("f") };
        for (ours, theirs) in [("f", "g"), ("g", "f"), ("g", "g")] {
            let with = |path: &'static str, text: &String| -> Tree {
                let rules = (!rules.is_empty()).then(|| (".gitattributes", rules.to_string()));
                rules.into_iter().chain([(path, text.clone())]).collect()
            };
            let after = with("g", &left);
            cases.push(("", with("f", &f), with(ours, &fo), with(theirs, &ft), after));
        }
    }
    let names: Vec<String> = (KINDS.iter())
        .flat_map(|kind| ["there", "here", "both"].map(|who| format!("{}, {who}", kind.0)))
        .collect();
    for (case, name) in cases.iter_mut().zip(&names) {
        case.0 = Box::leak(name.clone().into_boxed_str());
    }
    hold(&cases, &["merge"]);
}

/// By every verb, beside what else the merge has.
#[test]
fn a_renamed_file_no_marks_go_in_is_ours_whatever_stands_beside_it() {
    let [f, fo, ft] = sides(["", "\0", ""]);
    let (g, go, gt) = (text("g", "end"), text("g", "ours"), text("g", "theirs"));
    let (n, m) = (text("n", "one"), text("m", "two"));
    let of = |files: &[(&'static str, &String)]| -> Tree {
        (files.iter())
            .map(|(path, text)| (*path, (*text).clone()))
            .collect()
    };
    let (mg, two) = (marks("g"), format!("{fo} and {n}"));
    let mut cases = vec![
        (
            "theirs renamed",
            of(&[("f", &f)]),
            of(&[("f", &fo)]),
            of(&[("g", &ft)]),
            of(&[("g", &fo)]),
        ),
        (
            "ours renamed",
            of(&[("f", &f)]),
            of(&[("g", &fo)]),
            of(&[("f", &ft)]),
            of(&[("g", &fo)]),
        ),
        (
            "both renamed",
            of(&[("f", &f)]),
            of(&[("g", &fo)]),
            of(&[("g", &ft)]),
            of(&[("g", &fo)]),
        ),
        (
            "each renamed it otherwise",
            of(&[("f", &f)]),
            of(&[("g", &fo)]),
            of(&[("h", &ft)]),
            of(&[("g", &fo), ("h", &ft)]),
        ),
        (
            "their new name is our folder",
            of(&[("f", &f)]),
            of(&[("f", &fo), ("g/in", &m)]),
            of(&[("g", &ft)]),
            of(&[("g/in", &m), ("g~", &fo)]),
        ),
        (
            "our new name is their folder",
            of(&[("f", &f)]),
            of(&[("g", &fo)]),
            of(&[("f", &ft), ("g/in", &m)]),
            of(&[("g/in", &m), ("g~", &fo)]),
        ),
        (
            "theirs renamed, another against a folder",
            of(&[("f", &f)]),
            of(&[("f", &fo), ("n", &n)]),
            of(&[("g", &ft), ("n/in", &m)]),
            of(&[("g", &fo), ("n/in", &m), ("n~", &n)]),
        ),
        (
            "renamed into a folder of its name",
            of(&[("f", &f)]),
            of(&[("f", &fo)]),
            of(&[("f/g", &ft)]),
            of(&[("f/g", &fo)]),
        ),
        (
            "moved up onto the name of its folder",
            of(&[("d/f", &f)]),
            of(&[("d/f", &fo)]),
            of(&[("d", &ft)]),
            of(&[("d", &fo)]),
        ),
        (
            "beside a renamed text",
            of(&[("f", &f), ("k", &g)]),
            of(&[("f", &fo), ("k", &go)]),
            of(&[("g", &ft), ("l", &gt)]),
            of(&[("g", &fo), ("l", &mg)]),
        ),
        // git has one of the two in the index alone, and the other at the name
        (
            "their new name is a file of ours",
            of(&[("f", &f)]),
            of(&[("f", &fo), ("g", &n)]),
            of(&[("g", &ft)]),
            of(&[("g~", &two)]),
        ),
        (
            "our new name is a file of theirs",
            of(&[("f", &f)]),
            of(&[("g", &fo)]),
            of(&[("f", &ft), ("g", &n)]),
            of(&[("g~", &two)]),
        ),
    ];
    #[cfg(unix)]
    cases.extend({
        let (link, x) = ("->to".to_string(), |text: &String| format!("x:{text}"));
        [
            (
                "their new name is our link",
                of(&[("f", &f)]),
                of(&[("f", &fo), ("g", &link)]),
                of(&[("g", &ft)]),
                of(&[("g", &link), ("g~", &fo)]),
            ),
            (
                "theirs renamed, and runs there",
                of(&[("f", &f)]),
                of(&[("f", &fo)]),
                of(&[("g", &x(&ft))]),
                of(&[("g", &x(&fo))]),
            ),
            (
                "theirs renamed, and runs here",
                of(&[("f", &f)]),
                of(&[("f", &x(&fo))]),
                of(&[("g", &ft)]),
                of(&[("g", &x(&fo))]),
            ),
            (
                "ours renamed, and runs there",
                of(&[("f", &f)]),
                of(&[("g", &fo)]),
                of(&[("f", &x(&ft))]),
                of(&[("g", &x(&fo))]),
            ),
            (
                "ours renamed, and ran before",
                of(&[("f", &x(&f))]),
                of(&[("g", &fo)]),
                of(&[("f", &x(&ft))]),
                of(&[("g", &fo)]),
            ),
        ]
    });
    hold(&cases, &VERBS);
}

/// Two files that get one name, one by each side: each stands once beside that name, merged, and no name holds a text without
/// what a side did to it. git writes the two in one file with marks in marks.
#[test]
fn two_files_that_get_one_name_stand_beside_it_each_once() {
    let [[f, fo, ft], [g, go, gt]] =
        ["f", "g"].map(|tag| ["end", "ours", "theirs"].map(|end| text(tag, end)));
    let (nul, n) = (|text: &String| format!("{text}\0"), text("n", "one"));
    let (mf, mg) = (marks("f"), marks("g"));
    let of = |files: &[(&'static str, &String)]| -> Tree {
        (files.iter())
            .map(|(path, text)| (*path, (*text).clone()))
            .collect()
    };
    let [fz, foz, ftz] = [&f, &fo, &ft].map(nul);
    let all = |of: [&String; 3]| of.map(|text| Some(text.clone()));
    let (fs, gs) = (all([&f, &fo, &ft]), all([&g, &go, &gt]));
    let gone = |mut of: [Option<String>; 3], side: usize| {
        of[side] = None;
        of
    };
    // (what it is, f by the ancestor, ours and theirs, g by them, what stands)
    let rows = [
        ("no edit", all([&f; 3]), all([&g; 3]), [&f, &g]),
        (
            "edited where it is",
            all([&f, &fo, &f]),
            all([&g, &g, &gt]),
            [&fo, &gt],
        ),
        (
            "edited where it was",
            all([&f, &f, &ft]),
            all([&g, &go, &g]),
            [&ft, &go],
        ),
        ("edited by both", fs.clone(), gs.clone(), [&mf, &mg]),
        (
            "one binary",
            all([&fz, &foz, &ftz]),
            gs.clone(),
            [&foz, &mg],
        ),
        (
            "one removed there",
            gone(fs.clone(), 2),
            gs.clone(),
            [&fo, &mg],
        ),
        ("one removed here", fs, gone(gs, 1), [&mf, &gt]),
    ];
    let two = |mut both: [String; 2]| -> Tree {
        both.sort();
        vec![("z~", both.join(" and "))]
    };
    let mut cases: Vec<Case> = (rows.into_iter())
        .map(|(name, [f, fo, ft], [g, go, gt], after)| {
            let tree = |files: [(&'static str, Option<String>); 2]| -> Tree {
                (files.into_iter())
                    .filter_map(|(path, text)| Some((path, text?)))
                    .collect()
            };
            let ours = tree([("z", fo), ("y", go)]);
            let theirs = tree([("x", ft), ("z", gt)]);
            let after = two(after.map(String::clone));
            (name, tree([("x", f), ("y", g)]), ours, theirs, after)
        })
        .collect();
    #[cfg(unix)]
    {
        let (link, far) = ("->to".to_string(), "->far".to_string());
        let new = |name, base: &[_], ours: &[_], theirs: &[_], after: &[_]| -> Case {
            (name, of(base), of(ours), of(theirs), of(after))
        };
        cases.extend([
            new(
                "one a link",
                &[("x", &link), ("y", &g)],
                &[("z", &link), ("y", &go)],
                &[("x", &link), ("z", &gt)],
                &[("z", &link), ("z~", &mg)],
            ),
            new(
                "one a link, that goes elsewhere there",
                &[("x", &link), ("y", &g)],
                &[("z", &link), ("y", &go)],
                &[("x", &far), ("z", &gt)],
                &[("z", &far), ("z~", &mg)],
            ),
            new(
                "both links",
                &[("x", &link), ("y", &far)],
                &[("z", &link), ("y", &far)],
                &[("x", &link), ("z", &far)],
                &[("z~", &format!("{far} and {link}"))],
            ),
            new(
                "a renamed link and their new file",
                &[("x", &link)],
                &[("z", &link)],
                &[("x", &link), ("z", &n)],
                &[("z", &link), ("z~", &n)],
            ),
        ]);
    }
    hold(&cases, &VERBS);
}

/// Such a file is written by the attributes of the name it was to have, whose text it is.
#[test]
fn a_file_beside_the_name_it_got_is_written_by_the_attributes_of_that_name() {
    let rules = (".gitattributes", "z text eol=crlf\n".to_string());
    let of = |files: &[(&'static str, String)]| -> Tree {
        std::iter::once(rules.clone())
            .chain(files.iter().cloned())
            .collect()
    };
    let (f, g, n) = (|end| text("f", end), |end| text("g", end), text("n", "one"));
    let there = [("x", f("theirs")), ("z", g("theirs"))];
    for (theirs, base) in [
        (&there, vec![("x", f("end")), ("y", g("end"))]),
        (&[("x", f("theirs")), ("z", n)], vec![("x", f("end"))]),
    ] {
        let mut ours = vec![("z", f("ours"))];
        ours.extend((base.len() == 2).then(|| ("y", g("ours"))));
        let case = ("", of(&base), of(&ours), of(theirs), Vec::new());
        for verb in VERBS {
            let (dir, _repo) = together(verb, &case, "", |_| {});
            let mut beside = 0;
            for entry in std::fs::read_dir(dir.path()).unwrap() {
                let entry = entry.unwrap();
                if entry.file_name().to_str().unwrap().starts_with("z~") {
                    let text = std::fs::read_to_string(entry.path()).unwrap();
                    assert!(text.lines().count() > 3);
                    assert_eq!(
                        text.matches('\n').count(),
                        text.matches("\r\n").count(),
                        "{verb}"
                    );
                    beside += 1;
                }
            }
            assert_eq!(beside, 2, "{verb}");
        }
    }
}

/// A person's `merge.conflictstyle` is every file's in a conflict: a renamed one has the marks one beside it has that is not.
#[test]
fn a_renamed_file_has_the_marks_the_style_asks_for() {
    let [f, fo, ft] = ["end", "ours", "theirs"].map(|end| text("f", &format!("{end}\nlast")));
    let of = |renamed: &'static str, text: &String| -> Tree {
        vec![(renamed, text.clone()), ("n", text.clone())]
    };
    for style in ["", "merge", "diff3", "zdiff3"] {
        let config = match style {
            "" => String::new(),
            _ => format!("[merge]\n\tconflictstyle = {style}\n"),
        };
        for (ours, theirs) in [("f", "g"), ("g", "f"), ("g", "g")] {
            let case: Case = ("", of("f", &f), of(ours, &fo), of(theirs, &ft), Vec::new());
            for verb in VERBS {
                let what = format!("{style}, {ours} and {theirs}, {verb}");
                let (dir, _repo) = together(verb, &case, &config, |_| {});
                let of = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
                // the names a label says are the renamed file's
                let plain = of("g").replace(":f\n", "\n").replace(":g\n", "\n");
                assert_eq!(plain, of("n"), "{what}");
                assert!(plain.contains("<<<<<<<"), "{what}");
                assert_eq!(plain.contains("|||||||"), style.ends_with('3'), "{what}");
            }
        }
    }
}

/// Attributes in conflict are read as they are left, as git reads them: with the ancestor's lines where the style has them.
#[test]
fn attributes_in_conflict_rule_by_the_lines_the_style_leaves() {
    let of = |rules: &str, end: &str| -> Tree {
        vec![(".gitattributes", rules.into()), ("f", text("f", end))]
    };
    let case: Case = (
        "",
        of("f text eol=crlf\n", "end"),
        of("f text eol=lf\n", "end"),
        of("n text\n", "theirs"),
        Vec::new(),
    );
    for style in ["merge", "diff3", "zdiff3"] {
        let config = format!("[merge]\n\tconflictstyle = {style}\n");
        for verb in VERBS {
            let (dir, _repo) = together(verb, &case, &config, |_| {});
            let there = std::fs::read_to_string(dir.path().join("f")).unwrap();
            assert!(there.contains("theirs"), "{style}, {verb}");
            assert_eq!(there.contains('\r'), style != "merge", "{style}, {verb}");
        }
    }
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
        let (dir, _repo) = together(verb, &case, config, |_| {});
        let there = stands(dir.path());
        assert_eq!(there.get("w/in"), Some(&marks("f")), "{verb}");
        assert_eq!(there.len(), 2, "{verb}: {:?}", there.keys());
    }
}
