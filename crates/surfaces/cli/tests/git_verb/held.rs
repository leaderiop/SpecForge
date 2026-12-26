//! What `specforge git commit` holds from its first change to its end (D-36(7)): a refused one leaves the index as it
//! was, its message is its own whatever another commits meanwhile, its hooks stage into it, and one stopped half-way
//! leaves no lock.

#![cfg(unix)]

use std::path::Path;
use std::time::{Duration, Instant};

use specforge_git::testing::Repo;

use super::hooks::hook;
use super::{committed, git};
use crate::support::{Cli, TestProject};

/// The binary under test as a word of a hook's shell line.
pub(super) fn quoted_binary() -> String {
    format!("'{}'", Cli::binary_dir().join("specforge").display())
}

pub(super) fn subjects(project: &TestProject) -> Vec<String> {
    let log = git(
        project,
        &["log", "--max", "500", "--pick", ".commits[].subject"],
    )
    .exits(0);
    log.stdout.lines().map(str::to_string).collect()
}

/// What of its own a commit left in the git directory.
pub(super) fn left(repo: &Repo) -> Vec<String> {
    let ours = |name: &str| name.ends_with(".lock") || name.starts_with("specforge-commit-");
    std::fs::read_dir(repo.git_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| ours(name))
        .collect()
}

#[test]
fn a_refused_commit_leaves_the_index_as_it_was() {
    let commits: &[&[&str]] = &[
        &["commit", "-a", "-m", "x"],
        &["commit", "--add", "new.txt", "-m", "x"],
        &["commit", "--remove", "a.txt", "-m", "x"],
        &["commit", "-m", "x", "--", "a.txt"],
    ];
    for (name, body) in [
        ("pre-commit", "exit 1"),
        ("prepare-commit-msg", "exit 1"),
        ("commit-msg", "exit 1"),
        ("commit-msg", ": > \"$1\""),
    ] {
        for args in commits {
            let (project, repo, first) = committed();
            repo.write("staged.txt", "s\n").stage(&["staged.txt"]);
            repo.write("a.txt", "two\n").write("new.txt", "n\n");
            hook(&repo, name, body);
            let before = std::fs::read(repo.git_dir().join("index")).unwrap();
            git(&project, args).exits(1);
            let after = std::fs::read(repo.git_dir().join("index")).unwrap();
            assert!(before == after, "{name} `{body}`, {args:?}");
            assert_eq!(repo.sha("HEAD"), first);
            assert_eq!(left(&repo), [""; 0], "{name}, {args:?}");
        }
    }
}

/// Another commit made while this one's hook runs keeps its own message, and this one is refused, as git refuses it: it
/// was planned on another `HEAD`.
#[test]
fn a_commit_made_during_anothers_hook_takes_no_message_of_it() {
    let (project, repo, _) = committed();
    hook(
        &repo,
        "commit-msg",
        &format!(
            "read -r line < \"$1\"\ncase \"$line\" in outer*) {} git commit --allow-empty -m inner >&2;; esac",
            quoted_binary()
        ),
    );
    let refused = git(&project, &["commit", "--allow-empty", "-m", "outer"]).exits(1);
    assert!(refused.stdout.contains("HEAD"), "{}", refused.stdout);
    assert_eq!(subjects(&project), ["inner", "first"]);
    assert_eq!(left(&repo), [""; 0]);
}

/// As git: a conflict is found before a hook runs or the last message is written over.
#[test]
fn a_commit_of_a_conflict_runs_no_hook_and_keeps_the_last_message() {
    let (project, repo, _) = committed();
    repo.write("a.txt", "side\n");
    git(&project, &["switch", "-c", "side"]).exits(0);
    git(&project, &["commit", "-a", "-m", "side"]).exits(0);
    git(&project, &["switch", "main"]).exits(0);
    repo.write("a.txt", "main\n");
    git(&project, &["commit", "-a", "-m", "the last"]).exits(0);
    git(&project, &["merge", "side"]).exits(1);
    hook(&repo, "pre-commit", ": > .git/ran");
    let refused = git(&project, &["commit", "-m", "x"]).exits(1);
    assert!(
        refused.stdout.contains("holds a conflict"),
        "{}",
        refused.stdout
    );
    assert!(!repo.git_dir().join("ran").exists());
    let last = std::fs::read_to_string(repo.git_dir().join("COMMIT_EDITMSG")).unwrap();
    assert_eq!(last.trim_end(), "the last");
}

/// As git: what a `pre-commit` hook stages is in the commit, whether the commit staged anything itself or not.
#[test]
fn what_a_hook_stages_is_committed() {
    for args in [
        &["commit", "-a", "-m", "x"][..],
        &["commit", "--allow-empty", "-m", "x"],
    ] {
        let (project, repo, _) = committed();
        hook(
            &repo,
            "pre-commit",
            &format!(
                "echo made > made.txt\n{} git add made.txt >&2",
                quoted_binary()
            ),
        );
        repo.write("a.txt", "two\n");
        let committed = git(&project, args).exits(0).answer();
        let files = committed["files"].to_string();
        assert!(files.contains("made.txt"), "{args:?}: {files}");
        let staged = git(&project, &["diff", "--staged", "--pick", ".files[].path"]).exits(0);
        assert_eq!(staged.stdout, "", "{args:?}");
    }
}

fn wait_for(path: &Path) {
    let start = Instant::now();
    while !path.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "{}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Stopped by each signal git removes its locks on, while a hook runs under the held index.
#[test]
fn a_commit_stopped_half_way_leaves_no_lock_and_the_index_as_it_was() {
    for signal in ["INT", "TERM", "HUP", "QUIT"] {
        for name in ["pre-commit", "commit-msg"] {
            let (project, repo, first) = committed();
            hook(&repo, name, "echo > running\nsleep 600");
            repo.write("a.txt", "two\n");
            let before = std::fs::read(repo.git_dir().join("index")).unwrap();
            let mut child = Cli::on(&project).start(&["git", "commit", "-a", "-m", "x"]);
            wait_for(&project.root().join("running"));
            assert!(repo.git_dir().join("index.lock").exists(), "held");
            let sent = std::process::Command::new("kill")
                .args([&format!("-{signal}"), &child.id().to_string()])
                .status()
                .unwrap();
            assert!(sent.success());
            assert!(!child.wait().unwrap().success(), "{signal}");
            assert_eq!(left(&repo), [""; 0], "{signal}, {name}");
            let after = std::fs::read(repo.git_dir().join("index")).unwrap();
            assert!(before == after, "{signal}, {name}");
            assert_eq!(repo.sha("HEAD"), first);
        }
    }
}

/// Many at once on one branch: each is made or refused, none is lost, and each that is made keeps its own message.
#[test]
fn commits_made_at_once_lose_none_and_mix_no_message() {
    let (project, repo, _) = committed();
    hook(&repo, "commit-msg", "exit 0");
    let made: Vec<String> = std::thread::scope(|scope| {
        let writers: Vec<_> = (0..4)
            .map(|who| {
                let project = &project;
                scope.spawn(move || {
                    (0..15)
                        .map(|n| format!("{who}-{n}"))
                        .filter(|word| {
                            git(project, &["commit", "--allow-empty", "-m", word]).code == 0
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        writers
            .into_iter()
            .flat_map(|writer| writer.join().unwrap())
            .collect()
    });
    let mut found = subjects(&project);
    assert_eq!(found.pop().as_deref(), Some("first"));
    let (mut made, mut sorted) = (made, found);
    made.sort();
    sorted.sort();
    assert_eq!(made, sorted);
    assert_eq!(left(&repo), [""; 0]);
}

/// A commit takes in every path it is given, one in another case beside one that is as the disk has it: neither is left out
/// without a word.
#[test]
fn a_commit_takes_in_a_path_typed_in_another_case() {
    let (project, repo, _) = committed();
    repo.write("Docs/new", "new\n").write("a.txt", "edited\n");
    if !repo.dir().join("DOCS").exists() {
        return;
    }
    let paths = ["--add", "docs/new", "--add", "a.txt"];
    let run = git(&project, &[&["commit", "-m", "x"], &paths[..]].concat()).exits(0);
    let made: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    assert_eq!(made["files"], serde_json::json!(["Docs/new", "a.txt"]));
}

/// As git: a folder typed with its slash is taken in, in whatever case, and one that has nothing new is not refused; its name
/// alone is, by the one it has. A slash makes no folder of a file.
#[test]
fn a_folder_typed_with_its_slash_is_taken_in_in_any_case() {
    let (project, repo, _) = committed();
    repo.write("Docs/new", "new\n").write("a.txt", "edited\n");
    if !repo.dir().join("DOCS").exists() {
        return;
    }
    let refused = git(&project, &["add", "docs"]).exits(1);
    assert!(refused.stdout.contains("docs is Docs here"));
    git(&project, &["add", "A.TXT/"]).exits(1);
    git(&project, &["add", "docs/"]).exits(0);
    git(&project, &["add", "docs/"]).exits(0);
    let staged = git(&project, &["diff", "--staged", "--pick", ".files[].path"]).exits(0);
    assert_eq!(staged.stdout, "Docs/new\n");
    repo.write("Docs/Sub/more", "new\n");
    let commit = ["commit", "-m", "x", "--add", "DOCS/sub/"];
    let run = git(&project, &commit).exits(0);
    let made: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    let files = serde_json::json!(["Docs/Sub/more", "Docs/new"]);
    assert_eq!(made["files"], files);
}
