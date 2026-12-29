//! The folder a file leaves empty, and the file that comes in its place or into it: before the writes or after them, as
//! git, by the verb. Every repository here is a throwaway one, since these verbs delete files.

use std::path::Path;

use specforge_effects::git::{
    Git, GitError, GitPlace, Merging, Picking, ResetMode, Restoring, Sha, SwitchTo,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{MINE, VERBS, commit, everything, forked, read, side, stage};
use super::place;
use super::written::folds;

/// A commit of `a.txt` and `files` on `parent`, made with no file on the disk.
fn holding(own: &git2::Repository, files: &[&str], text: &str, parent: git2::Oid) -> git2::Oid {
    let repo = gix::open_opts(own.path(), gix::open::Options::isolated()).unwrap();
    let mut tree = repo.edit_tree(repo.empty_tree().id).unwrap();
    for (path, text) in [("a.txt", "a\n")]
        .into_iter()
        .chain(files.iter().map(|path| (*path, text)))
    {
        let blob = repo.write_blob(text).unwrap().detach();
        (tree.upsert(path, gix::objs::tree::EntryKind::Blob, blob)).unwrap();
    }
    let tree = git2::Oid::from_str(&tree.write().unwrap().to_string()).unwrap();
    let who = git2::Signature::new("a", "a@x", &git2::Time::new(1_700_000_000, 0)).unwrap();
    let (tree, parent) = (own.find_tree(tree).unwrap(), own.find_commit(parent));
    own.commit(None, &who, &who, "by hand", &tree, &[&parent.unwrap()])
        .unwrap()
}

/// Every file under `at` but `a.txt`, and every folder with nothing in it, as the disk spells them.
fn spelled(top: &Path, at: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        let rel = path
            .strip_prefix(top)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        if rel == ".git" || rel == "a.txt" {
            continue;
        }
        if path.is_dir() {
            let in_it = spelled(top, &path);
            out.extend(if in_it.is_empty() { vec![rel] } else { in_it });
        } else {
            out.push(rel);
        }
    }
    out.sort();
    out
}

/// `had` on `main`, `comes` on `side`, and what `verb` needs to bring the second. A hand `deleted` the first, or did not.
fn replaced(verb: &str, had: &str, comes: &[&str], deleted: bool) -> (tempfile::TempDir, Repo) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a\n").write(had, "ours\n");
    repo.commit_all("first");
    folds(&repo);
    let own = git2::Repository::open(repo.dir()).unwrap();
    let head = own.head().unwrap().target().unwrap();
    let other = holding(&own, comes, "theirs\n", head);
    repo.branch("side", &other.to_string());
    match verb {
        "revert HEAD" => {
            let back = holding(&own, &[had], "ours\n", other);
            repo.set_ref("refs/heads/main", &back.to_string());
        }
        "stash pop" => {
            let index = holding(&own, &[had], "ours\n", head);
            let tree = own.find_commit(other).unwrap().tree().unwrap();
            let parents = [head, index].map(|id| own.find_commit(id).unwrap());
            let who = parents[0].author();
            let parents = [&parents[0], &parents[1]];
            let stash = (own.commit(None, &who, &who, "WIP on main", &tree, &parents)).unwrap();
            own.reference_ensure_log("refs/stash").unwrap();
            (own.reference("refs/stash", stash, true, "WIP on main")).unwrap();
        }
        _ => {}
    }
    if deleted {
        repo.delete(had);
    }
    (dir, repo)
}

/// The verbs that put another commit's files in the worktree, `git restore`'s two first.
const PUTTING: [&str; 9] = [
    "restore -s side .",
    "restore -s side -S -W .",
    "reset --hard side",
    "switch side",
    "merge side",
    "cherry-pick side",
    "cherry-pick -n side",
    "revert HEAD",
    "stash pop",
];

fn put(verb: &str, repo: &Repo) -> Result<(), GitError> {
    let at = place(repo);
    let from_side = |both| Restoring {
        source: Some(side(repo)),
        staged: both,
        worktree: both,
        ..Restoring::default()
    };
    match verb {
        "restore -s side ." => Gix::default().restore(&at, &everything(), &from_side(false)),
        "restore -s side -S -W ." => Gix::default().restore(&at, &everything(), &from_side(true)),
        "stash pop" => Gix::default().stash_pop(&at, 0),
        _ => (VERBS.iter().find(|(name, _)| *name == verb).unwrap().1)(&at, repo),
    }
}

/// As git: `restore` takes the folders it leaves empty away once it has written, so what comes under their name in another
/// case comes into them. Every other verb takes them away first.
#[test]
fn an_emptied_folder_goes_before_or_after_the_files_that_come_by_the_verb() {
    let mut wrong = Vec::new();
    for (had, comes, by_restore, by_another) in [
        ("D/x", "d/x", "D/x", "d/x"),
        ("D/x", "d/y", "D/y", "d/y"),
        ("D/E/x", "d/e/x", "D/E/x", "d/e/x"),
        ("D/x", "D", "D", "D"),
        ("D/E/x", "D", "D", "D"),
        ("D", "D/x", "D/x", "D/x"),
        ("D", "d/x", "d/x", "d/x"),
        ("D/x", "e/x", "e/x", "e/x"),
    ] {
        for deleted in [true, false] {
            for (n, verb) in PUTTING.iter().enumerate() {
                let (dir, repo) = replaced(verb, had, &[comes], deleted);
                let done = put(verb, &repo);
                let folds = repo.dir().join("A.TXT").exists();
                let right = if n < 2 && folds {
                    by_restore
                } else {
                    by_another
                };
                let there = spelled(dir.path(), dir.path());
                let text = read(&dir.path().join(comes));
                if done.is_err() || there != [right] || text.as_deref() != Some("theirs\n") {
                    let state = if deleted { "deleted" } else { "there" };
                    wrong.push(format!(
                        "{verb}, {had} {state}, {comes} comes: {there:?} {done:?}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "not as git:\n{}", wrong.join("\n"));
}

/// Wherever the folder goes, a failure in the middle leaves it, and its file, as they were.
#[cfg(unix)]
#[test]
fn a_failure_in_the_middle_leaves_the_folder_that_was_to_go() {
    use std::os::unix::fs::PermissionsExt;
    for verb in PUTTING {
        for deleted in [true, false] {
            let (dir, repo) = replaced(verb, "D/x", &["d/x", "shut/new"], deleted);
            let shut = dir.path().join("shut");
            std::fs::create_dir(&shut).unwrap();
            let mode =
                |mode| std::fs::set_permissions(&shut, PermissionsExt::from_mode(mode)).unwrap();
            mode(0o555);
            if std::fs::write(shut.join("probe"), "").is_ok() {
                return; // the superuser writes anywhere
            }
            let done = put(verb, &repo);
            mode(0o755);
            let why = done.unwrap_err();
            assert!(why.0.contains("Every file is back"), "{verb}: {why}");
            let left = if deleted { "D" } else { "D/x" };
            assert_eq!(spelled(dir.path(), dir.path()), [left, "shut"], "{verb}");
            let text = read(&dir.path().join("D/x"));
            assert_eq!(text.as_deref(), (!deleted).then_some("ours\n"), "{verb}");
        }
    }
}

/// The folder of a submodule never checked out is one that is emptied like any other: as git, what it leaves empty goes too.
#[test]
fn an_empty_submodule_takes_the_folder_above_it_along() {
    for verb in PUTTING.iter().take(6) {
        let (dir, repo) = replaced(verb, "D/x", &["e/x"], false);
        let head = repo.sha("HEAD");
        repo.gitlink("libs/sub", &head);
        let own = git2::Repository::open(repo.dir()).unwrap();
        let tree = own.index().unwrap().write_tree().unwrap();
        let (tree, on) = (own.find_tree(tree), own.head().unwrap().peel_to_commit());
        let (tree, on) = (tree.unwrap(), on.unwrap());
        let who = on.author();
        let on = (own.commit(Some("HEAD"), &who, &who, "a submodule", &tree, &[&on])).unwrap();
        repo.branch("side", &holding(&own, &["e/x"], "theirs\n", on).to_string());
        std::fs::create_dir_all(dir.path().join("libs/sub")).unwrap();
        put(verb, &repo).unwrap();
        assert_eq!(spelled(dir.path(), dir.path()), ["e/x"], "{verb}");
    }
}

/// A folder nobody may list is passed over by the search for untracked files, so what stands in it is in no stash and nobody was told
/// of it: no verb writes over it. An empty folder is no loss.
#[cfg(unix)]
#[test]
fn nothing_goes_over_what_stands_in_a_folder_nobody_may_list() {
    use std::os::unix::fs::PermissionsExt as _;
    // what stands there, the folder that is shut and how, and the file of mine
    const KINDS: [(&str, &str, u32, &str); 8] = [
        ("p/f", "p", 0o311, "p/f/x"),
        ("p/f", "p", 0, "p/f/x"),
        ("p/f", "p", 0o311, "p/f/x.ign"),
        ("p/f", "p/f", 0o311, "p/f/x"),
        ("p/f", "p/f/in", 0o311, "p/f/in/x"),
        ("p/q/r", "p", 0o311, "p/q/r/x"),
        ("p/l", "p", 0o311, "p/l/x"),
        ("p/q", "p", 0o311, "p/q"),
    ];
    let shut = |dir: &Path, bits| {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(bits)).unwrap();
    };
    let start = |said: bool, over: &str| {
        let (dir, repo) = forked();
        repo.write("p/f", "f\n").write("p/q/r", "r\n");
        std::os::unix::fs::symlink("f", dir.path().join("p/l")).unwrap();
        repo.write(".gitignore", "*.ign\n").commit_all("with them");
        repo.config(&format!("[core]\n\tignorecase = {said}\n"));
        let at = dir.path().join(over);
        match at.is_dir() {
            true => std::fs::remove_dir_all(at).unwrap(),
            false => std::fs::remove_file(at).unwrap(),
        }
        (dir, repo)
    };
    let mut wrong = Vec::new();
    for said in [false, true] {
        for (over, folder, bits, mine) in KINDS {
            for (verb, run) in VERBS {
                let (dir, repo) = start(said, over);
                repo.write(mine, MINE);
                let folder = dir.path().join(folder);
                shut(&folder, bits);
                if std::fs::read_dir(&folder).is_ok() {
                    return shut(&folder, 0o755); // an administrator lists all
                }
                let done = run(&place(&repo), &repo);
                shut(&folder, 0o755);
                if read(&dir.path().join(mine)).as_deref() != Some(MINE) {
                    wrong.push(format!(
                        "{said}, {mine}, {folder:?} {bits:o}, {verb}: {done:?}"
                    ));
                }
            }
        }
        for (verb, run) in VERBS
            .iter()
            .filter(|(verb, _)| ["stash push -u", "restore ."].contains(verb))
        {
            let (dir, repo) = start(said, "p/f");
            std::fs::create_dir(dir.path().join("p/f")).unwrap();
            shut(&dir.path().join("p"), 0o311);
            let done = run(&place(&repo), &repo);
            shut(&dir.path().join("p"), 0o755);
            if done.is_err() || read(&dir.path().join("p/f")).as_deref() != Some("f\n") {
                wrong.push(format!("{said}, an empty folder, {verb}: {done:?}"));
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

/// The entry of a repository inside the worktree says nothing of a file that stands in its place: where a verb takes the entry away
/// and puts nothing there, what is there stays.
#[cfg(unix)]
#[test]
fn what_stands_where_a_repository_was_stays_when_its_entry_goes() {
    type Verb = (&'static str, fn(&GitPlace, &Sha) -> Result<(), GitError>);
    const TAKES: &[Verb] = &[
        ("reset --hard", |at, to| {
            Gix::default().reset(at, to, "without", ResetMode::Hard)
        }),
        ("restore -S -W .", |at, to| {
            let both = Restoring {
                source: Some(to.clone()),
                staged: true,
                worktree: true,
                ..Restoring::default()
            };
            Gix::default().restore(at, &everything(), &both)
        }),
        ("switch", |at, _| {
            Gix::default().switch(at, "without", SwitchTo::Existing)
        }),
        ("merge", |at, to| {
            let merging = Merging {
                message: "m\n".into(),
                name: "without".into(),
                ..Merging::default()
            };
            Gix::default().merge(at, to, &merging).map(drop)
        }),
        ("cherry-pick", |at, to| {
            (Gix::default().pick(at, to, false, Picking::Recorded)).map(drop)
        }),
        ("cherry-pick -n", |at, to| {
            (Gix::default().pick(at, to, false, Picking::Staged)).map(drop)
        }),
        ("stash push", |at, _| {
            Gix::default().stash_push(at, None, false).map(drop)
        }),
        ("stash push -u", |at, _| {
            Gix::default().stash_push(at, None, true).map(drop)
        }),
    ];
    const KINDS: [(&str, &str); 5] = [
        ("p/s", "a file"),
        ("p/s", "ignored"),
        ("p/s", "a link"),
        ("p/s/in", "in a folder"),
        ("p/s/in", "ignored"),
    ];
    let mut wrong = Vec::new();
    for (verb, run) in TAKES {
        for (mine, kind) in KINDS {
            let (dir, repo) = forked();
            let (own, at) = (dir.path().join("p/s"), dir.path().join(mine));
            Repo::init(&own).write("own", "own\n").commit_all("own");
            stage(&repo, "p/s");
            commit(&repo);
            let with = repo.sha("HEAD");
            std::fs::remove_dir_all(&own).unwrap();
            repo.stage(&["p/s"]);
            let without = repo.commit("without");
            repo.branch("without", &without).branch("main", &with);
            stage_as(&repo, &with);
            match kind {
                "a link" => std::os::unix::fs::symlink(MINE, &at).unwrap(),
                _ => _ = repo.write(mine, MINE),
            }
            if kind == "ignored" {
                let rules = repo.git_dir().join("info/exclude");
                std::fs::create_dir_all(rules.parent().unwrap()).unwrap();
                std::fs::write(rules, "s\nin\n").unwrap();
            }
            if verb.starts_with("stash") {
                repo.write("a.txt", MINE); // the file alone is no change to a stash
            }
            let done = run(&place(&repo), &Sha::new(without));
            let there = read(&at).or_else(|| Some(at.read_link().ok()?.display().to_string()));
            let stashed = || {
                let own = git2::Repository::open(repo.dir()).unwrap();
                let holds = |of: &str| {
                    let held = own.revparse_single(&format!("{of}:{mine}"));
                    held.is_ok_and(|it| it.kind() == Some(git2::ObjectType::Blob))
                };
                holds("refs/stash") || holds("refs/stash^3")
            };
            if there.as_deref() != Some(MINE) && !stashed() {
                wrong.push(format!("{verb}, {mine}, {kind}: {done:?}"));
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

/// The index of `repo` as the commit `sha` has it, and no file of the worktree touched.
#[cfg(unix)]
fn stage_as(repo: &Repo, sha: &str) {
    Gix::default()
        .reset(&place(repo), &Sha::new(sha), "main", ResetMode::Mixed)
        .unwrap();
}
