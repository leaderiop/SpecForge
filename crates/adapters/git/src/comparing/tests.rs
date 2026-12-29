//! What a comparison asks of the disk, counted: a time says what else this machine does.

#![allow(clippy::unwrap_used, reason = "a test's unwrap is its assertion")]

use std::cell::Cell;

use specforge_effects::git::{Git as _, GitError, GitPlace, Located, Staging};

use crate::Gix;
use crate::testing::Repo;

thread_local! {
    /// The folders this thread has listed for their names.
    pub(super) static READ: Cell<usize> = const { Cell::new(0) };
}

/// The names of a folder asked anew for each file are two readings of each in a comparison.
const FILES: usize = 200;

type Verb = fn(&GitPlace) -> Result<(), GitError>;

/// The folders `verb` lists where the index has `files` files in `Docs/` and the disk calls it `docs/`.
fn read(files: usize, verb: Verb) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    for n in 0..files {
        repo.write(&format!("docs/{n}"), "ours\n");
    }
    let named: Vec<_> = (0..files).map(|n| format!("Docs/{n}")).collect();
    repo.stage(&named.iter().map(String::as_str).collect::<Vec<_>>());
    repo.commit("many");
    repo.config("[core]\n\tignorecase = false\n");
    let Located::Repo(place) = crate::locate::locate(repo.dir()) else {
        panic!("a repository");
    };
    READ.set(0);
    verb(&place).unwrap();
    READ.get()
}

/// A folder is read once for a comparison and not for each of its files. A verb compares more than once, and once more where a
/// file is as new as its index, so what holds is that the reads are far from as many as the files.
#[test]
fn a_folder_the_disk_spells_another_way_is_read_once() {
    let verbs: [Verb; 2] = [
        |at| {
            let all = Staging {
                all: true,
                ..Staging::default()
            };
            Gix::default().stage(at, &all)
        },
        |at| Gix::default().stash_push(at, None, true).map(drop),
    ];
    for verb in verbs {
        let read = read(FILES, verb);
        assert!(read < FILES / 2, "{read} folders for {FILES} files");
    }
}
