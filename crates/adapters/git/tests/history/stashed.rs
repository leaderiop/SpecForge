//! What a stash of the untracked files leaves in the worktree, and what the pop of one gives back where a file has a folder
//! in its place. Every repository here is a throwaway one, since these verbs delete files.

use specforge_effects::git::Git;
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::door::{MINE, read};
use super::place;

/// git takes the untracked files off, then compares what is left with `HEAD`. On macOS an entry that spells its accents one
/// way has its file listed under the other: that file goes with the untracked ones, and is written again.
/// Elsewhere the two are two names, and the file an entry spells is its own.
#[test]
fn a_stash_leaves_the_file_an_entry_spells_in_another_form() {
    for path in ["e\u{301}.txt", "e\u{301}/in.txt", "a/e\u{301}/in.txt"] {
        for edited in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let repo = Repo::init(dir.path());
            repo.write("a.txt", "a\n");
            repo.commit_all("first");
            super::written::beside(&repo, &[(0o100_644, path, "one\n")]);
            let (git, at) = (Gix::default(), place(&repo));
            let to = specforge_effects::git::SwitchTo::Existing;
            git.switch(&at, "side", to).unwrap();
            repo.config("[core]\n\tprecomposeunicode = true\n");
            repo.write("a.txt", MINE).write("new.txt", MINE);
            if edited {
                repo.write(path, MINE);
            }
            git.stash_push(&at, None, true).unwrap().unwrap();
            let there = |name: &str| read(&dir.path().join(name));
            assert_eq!(there(path).as_deref(), Some("one\n"), "{path}");
            assert_eq!(there("a.txt").as_deref(), Some("a\n"), "{path}");
            assert_eq!(there("new.txt"), None, "{path}");
        }
    }
}

/// A tracked file that is a folder now, its files untracked: the stash has the file deleted and the folder beside, where git's
/// own has both at one path and pops nowhere, in git either. This one pops in both.
#[test]
fn a_stash_of_a_folder_in_a_files_place_pops_here_and_in_git() {
    for by_git in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::init(dir.path());
        repo.write("a.txt", "a\n").write("t", "t\n");
        repo.commit_all("first");
        repo.write("a.txt", MINE).delete("t");
        repo.write("t/mine", MINE).write("t/n/deep", MINE);
        let (git, at) = (Gix::default(), place(&repo));
        git.stash_push(&at, None, true).unwrap().unwrap();
        let there = |name: &str| read(&dir.path().join(name));
        assert_eq!(there("t").as_deref(), Some("t\n"));
        if by_git {
            let popped = std::process::Command::new("git")
                .args(["stash", "pop"])
                .current_dir(dir.path())
                .env("GIT_CONFIG_GLOBAL", dir.path().join("none"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .unwrap();
            assert!(popped.status.success(), "{popped:?}");
        } else {
            git.stash_pop(&at, 0).unwrap();
        }
        for name in ["a.txt", "t/mine", "t/n/deep"] {
            assert_eq!(there(name).as_deref(), Some(MINE), "{name}, {by_git}");
        }
        assert_eq!(git.stashes(&at).unwrap().len(), 0);
    }
}
