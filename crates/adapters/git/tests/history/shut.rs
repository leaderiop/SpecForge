//! A folder its user may enter and not list (mode 0311). libgit2 finds the files of a worktree by listing it, so what it says of one in
//! there is worked out again; git asks for each file by its name. So a verb does there what it does where the folder can be listed.

use std::fs::{File, Permissions};
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink};
use std::path::Path;
use std::time::{Duration, SystemTime};

use specforge_effects::git::{
    Git, GitError, GitPlace, Recording, ResetMode, Restoring, Sha, Staging, SwitchTo,
};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{commit, everything, flag, forked, stage};
use super::place;
use super::writes::commit_only;

fn mode(at: &Path, bits: u32) {
    std::fs::set_permissions(at, Permissions::from_mode(bits)).unwrap();
}

fn times(at: &Path, to: SystemTime) {
    File::open(at).unwrap().set_modified(to).unwrap();
}

fn runs(repo: &Repo, path: &str, bits: u32) {
    mode(&repo.dir().join(path), bits);
}

fn link(repo: &Repo, path: &str, to: &str) {
    repo.delete(path);
    symlink(to, repo.dir().join(path)).unwrap();
}

/// Another commit of the repository at `path`, of its one file.
fn next(repo: &Repo, path: &str) {
    let own = Repo::at(&repo.dir().join(path));
    own.write("own", "next\n").stage(&["own"]);
    own.commit("next");
}

/// The entry of each of `paths` with the second, the place and the size its file has now: what is done to a file in the second it was
/// staged leaves no other mark than this.
fn in_that_second(repo: &Repo, paths: &[&str]) {
    let own = git2::Repository::open(repo.dir()).unwrap();
    let mut index = own.index().unwrap();
    for path in paths {
        let meta = repo.dir().join(path).symlink_metadata().unwrap();
        let mut entry = index.get_path(Path::new(path), 0).unwrap();
        let second = |at: i64| git2::IndexTime::new(i32::try_from(at).unwrap(), 0);
        (entry.ctime, entry.mtime) = (second(meta.ctime()), second(meta.mtime()));
        (entry.ino, entry.file_size) = (meta.ino() as u32, meta.len() as u32);
        index.add(&entry).unwrap();
    }
    index.write().unwrap();
}

/// The folder of the repository at `path` with nothing in it.
fn emptied(repo: &Repo, path: &str) {
    let own = repo.dir().join(path);
    std::fs::remove_dir_all(&own).unwrap();
    std::fs::create_dir(own).unwrap();
}

/// The files of `p`, each the one that a line of [`many`] changes, and the repositories in it.
const FILES: [(&str, &str); 14] = [
    ("p/edited", "f\n"),
    ("p/sized", "f\n"),
    ("p/gone", "f\n"),
    ("p/touched", "f\n"),
    ("p/runs", "f\n"),
    ("p/ran", "f\n"),
    ("p/file", "f\n"),
    ("p/assumed", "f\n"),
    ("p/skipped", "f\n"),
    ("p/as", "f\n"),
    ("p/ends.t", "1\r\n2\r\n"),
    ("p/id.c", "$Id: 0123 $\n"),
    ("p/empty", ""),
    ("p/.gitattributes", "*.t text eol=crlf\n*.c ident\n"),
];
const LINKS: [&str; 2] = ["p/elsewhere", "p/link"];
const OWN: [&str; 4] = ["p/moved", "p/grown", "p/dirty", "p/bare"];

/// All that can become of a file and stands in no other's way.
fn many(repo: &Repo) {
    repo.write("p/edited", "mine\n").write("p/sized", "g\n");
    repo.delete("p/gone");
    times(&repo.dir().join("p/touched"), SystemTime::UNIX_EPOCH);
    runs(repo, "p/runs", 0o755);
    runs(repo, "p/ran", 0o644);
    link(repo, "p/file", "f\n");
    link(repo, "p/elsewhere", "g");
    repo.delete("p/link").write("p/link", "f");
    flag(repo, "p/assumed", false);
    runs(repo, "p/assumed", 0o755);
    flag(repo, "p/skipped", true);
    repo.write("p/skipped", "mine\n")
        .write("p/ends.t", "1\n2\n")
        .write("p/id.c", "$Id$\n");
    next(repo, "p/moved");
    repo.write("p/grown/more", "more\n");
    next(repo, "p/grown");
    repo.write("p/dirty/own", "mine\n");
    emptied(repo, "p/bare");
    in_that_second(repo, &["p/runs", "p/ran", "p/moved", "p/assumed"]);
}

/// What became of files of `p`, with what the configuration says.
type State = (&'static str, &'static str, fn(&Repo));

/// Another text of its size, in the second it was staged and the index was written: only the text tells it.
const RACY: &str = "of its size, and its time";

const STATES: [State; 9] = [
    ("many", "", many),
    ("as they were", "", |_| {}),
    (RACY, "", |repo| {
        repo.write("p/sized", "g\n");
        in_that_second(repo, &["p/sized"]);
    }),
    ("runs, and it is no matter", "filemode = false", |repo| {
        runs(repo, "p/runs", 0o755);
    }),
    ("a file is a link here", "symlinks = false", |repo| {
        _ = repo.delete("p/link").write("p/link", "f");
    }),
    ("line ends that are no matter", "autocrlf = true", |repo| {
        _ = repo.write("p/edited", "f\r\n");
    }),
    ("the attributes gone", "", |repo| {
        _ = repo.delete("p/.gitattributes");
    }),
    ("nobody may read it", "", |repo| {
        repo.write("p/edited", "mine\n");
        runs(repo, "p/edited", 0);
    }),
    ("such a file for a repository", "", |repo| {
        std::fs::remove_dir_all(repo.dir().join("p/moved")).unwrap();
        repo.write("p/moved", "mine\n");
        runs(repo, "p/moved", 0);
    }),
];

type Verb = fn(&GitPlace, &Repo) -> Result<(), GitError>;

/// Every path of `p` the index has, by its name.
fn each() -> Vec<String> {
    let files = FILES.iter().map(|(path, _)| *path);
    (files.chain(LINKS).chain(OWN)).map(String::from).collect()
}

/// The verbs that ask what changed, then those that write; the first four are of both kinds.
const VERBS: [(&str, Verb); 10] = [
    ("commit -a", |at, _| {
        let staging = Staging {
            all: true,
            ..Staging::default()
        };
        Gix::default().stage(at, &staging)
    }),
    ("commit -- them", |at, _| {
        commit_only(at, "c\n", &each(), &Recording::default()).map(drop)
    }),
    ("restore .", |at, _| {
        Gix::default().restore(at, &everything(), &Restoring::default())
    }),
    ("stash push -u", |at, _| {
        Gix::default().stash_push(at, None, true).map(drop)
    }),
    ("add them", |at, _| {
        let staging = Staging {
            // git takes no path that is left out
            add: (each().into_iter())
                .filter(|path| path != "p/skipped")
                .collect(),
            ..Staging::default()
        };
        Gix::default().stage(at, &staging)
    }),
    ("commit -- a.txt them", |at, _| {
        let mut paths = each();
        paths.push("a.txt".into());
        commit_only(at, "c\n", &paths, &Recording::default()).map(drop)
    }),
    ("restore them", |at, _| {
        Gix::default().restore(at, &each(), &Restoring::default())
    }),
    ("reset --hard", |at, repo| {
        let head = Sha::new(repo.sha("HEAD"));
        Gix::default().reset(at, &head, "HEAD", ResetMode::Hard)
    }),
    ("stash push", |at, _| {
        Gix::default().stash_push(at, None, false).map(drop)
    }),
    ("switch side", |at, _| {
        Gix::default().switch(at, "side", SwitchTo::Existing)
    }),
];

/// A repository with each kind of file in `p`, `said` in its `[core]`.
fn shelf(said: &str) -> (tempfile::TempDir, Repo) {
    let (dir, repo) = forked();
    for (path, text) in FILES {
        repo.write(path, text);
    }
    runs(&repo, "p/ran", 0o755);
    for path in LINKS {
        symlink("f", dir.path().join(path)).unwrap();
    }
    for path in OWN {
        let own = Repo::init(&dir.path().join(path));
        own.write("own", "own\n").commit_all("own");
    }
    stage(&repo, "p");
    commit(&repo);
    repo.config(&format!("[core]\n\t{said}\n"));
    repo.write("a.txt", "mine\n");
    (dir, repo)
}

/// The commit's files, the index's, the stash's and the disk's.
fn all_of(repo: &Repo) -> Vec<String> {
    let own = git2::Repository::open(repo.dir()).unwrap();
    let mut all = Vec::new();
    for name in ["HEAD", "refs/stash", "refs/stash^2"] {
        let Ok(tree) = own.revparse_single(name).and_then(|it| it.peel_to_tree()) else {
            continue;
        };
        let mut index = git2::Index::new().unwrap();
        index.read_tree(&tree).unwrap();
        all.extend((index.iter()).map(|entry| told(name, &entry)));
    }
    all.extend((own.index().unwrap().iter()).map(|entry| told("index", &entry)));
    let own = OWN.iter().map(|path| format!("{path}/own"));
    for path in each().into_iter().chain(own) {
        let at = repo.dir().join(&path);
        let here = at.symlink_metadata().ok().map(|meta| {
            let text = match (meta.is_symlink(), meta.is_file()) {
                (true, _) => at.read_link().unwrap().display().to_string(),
                (_, true) => {
                    mode(&at, meta.permissions().mode() | 0o600);
                    std::fs::read_to_string(&at).unwrap()
                }
                _ => String::new(),
            };
            (meta.permissions().mode() & 0o100, text)
        });
        all.push(format!("disk: {path} {here:?}"));
    }
    all
}

fn told(of: &str, entry: &git2::IndexEntry) -> String {
    let path = String::from_utf8_lossy(&entry.path);
    format!("{of}: {path} {:o} {}", entry.mode, entry.id)
}

#[test]
fn a_verb_does_in_a_folder_nobody_may_list_what_it_does_in_another() {
    let after = |said: &str, (name, more, change): &State, verb: Verb, bits: u32| {
        let (dir, repo) = shelf(&format!("ignorecase = {said}\n\t{more}"));
        change(&repo);
        if *name != RACY {
            // later than its files, so what git reads of one without opening it is enough
            let later = SystemTime::now() + Duration::from_secs(100);
            times(&repo.git_dir().join("index"), later);
        }
        let shut = dir.path().join("p");
        mode(&shut, bits);
        let listed = std::fs::read_dir(&shut).is_ok();
        let done = verb(&place(&repo), &repo);
        mode(&shut, 0o755);
        (listed, done.err(), all_of(&repo))
    };
    let mut wrong = Vec::new();
    for state in &STATES {
        let (settings, verbs): (&[_], &[_]) = match state.0 {
            "many" => (&["false", "true"], &VERBS),
            _ => (&["true"], &VERBS[..4]),
        };
        for (said, (name, verb)) in
            (settings.iter()).flat_map(|said| verbs.iter().map(move |verb| (said, verb)))
        {
            let (_, plain, want) = after(said, state, *verb, 0o755);
            let (listed, shut, got) = after(said, state, *verb, 0o311);
            if listed {
                return; // an administrator lists all
            }
            let not_in = |of: &[String], other: &[String]| -> Vec<String> {
                (of.iter().filter(|one| !other.contains(one)).cloned()).collect()
            };
            let (left, more) = (not_in(&want, &got), not_in(&got, &want));
            if !left.is_empty() || !more.is_empty() || plain.is_some() != shut.is_some() {
                wrong.push(format!(
                    "{}, {said}, {name}: {plain:?} {shut:?}\n  listed {left:#?}\n  shut {more:#?}",
                    state.0
                ));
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
