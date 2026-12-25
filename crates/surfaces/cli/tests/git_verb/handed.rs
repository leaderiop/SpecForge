//! What each hook of a commit is handed, and what of its work is taken (ADR 0339 D5): the message in git's own file and
//! in its own, the index by git's name for it, and the commit a merge, a cherry-pick or a revert makes. Each reading was
//! taken beside git 2.54.

#![cfg(unix)]

use serde_json::json;
use specforge_git::testing::Repo;

use super::held::{left, quoted_binary, subjects};
use super::hooks::hook;
use super::{committed, git};
use crate::support::TestProject;

/// The message of `HEAD`.
fn message(project: &TestProject) -> String {
    let log = git(project, &["log", "--max", "1", "--pick", ".commits[0]"]);
    let commit = log.exits(0).json();
    let part = |name: &str| commit[name].as_str().unwrap_or_default().to_string();
    let whole = format!("{}\n\n{}", part("subject"), part("body"));
    whole.trim_end().to_string()
}

fn files(project: &TestProject) -> Vec<String> {
    let base = ["diff", "--base", "HEAD~1", "--head", "HEAD"];
    let diff = git(project, &[&base[..], &["--pick", ".files[].path"]].concat());
    let mut files: Vec<String> = diff.exits(0).stdout.lines().map(str::to_string).collect();
    files.sort();
    files
}

fn staged(project: &TestProject) -> String {
    let diff = git(project, &["diff", "--staged", "--pick", ".files[].path"]);
    diff.exits(0).stdout.trim_end().replace('\n', " ")
}

/// What the hooks noted, a line each.
fn noted(repo: &Repo) -> Vec<String> {
    std::fs::read_to_string(repo.git_dir().join("noted"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// `main` and `side` apart by a file each: `HEAD` on `main`.
fn forked() -> (TestProject, Repo) {
    let (project, repo, _) = committed();
    git(&project, &["switch", "-c", "side"]).exits(0);
    repo.write("side.txt", "s\n");
    git(&project, &["commit", "--add", "side.txt", "-m", "side"]).exits(0);
    git(&project, &["switch", "main"]).exits(0);
    repo.write("main.txt", "m\n");
    git(&project, &["commit", "--add", "main.txt", "-m", "main"]).exits(0);
    (project, repo)
}

const EACH_COMMIT: [&[&str]; 4] = [
    &["commit", "-m", "x"],
    &["commit", "-a", "-m", "x"],
    &["commit", "-m", "x", "--", "a.txt"],
    &["commit", "-C", "side"],
];

/// A tree with something staged and something not, for each of [`EACH_COMMIT`].
fn ready() -> (TestProject, Repo) {
    let (project, repo) = forked();
    repo.write("main.txt", "staged\n").stage(&["main.txt"]);
    repo.write("a.txt", "edited\n");
    (project, repo)
}

#[test]
fn an_edit_of_gits_own_message_file_is_in_the_message() {
    let edit = "echo 'Ticket: 1' >> .git/COMMIT_EDITMSG";
    for name in ["prepare-commit-msg", "commit-msg"] {
        for args in EACH_COMMIT {
            let (project, repo) = ready();
            hook(&repo, name, edit);
            git(&project, args).exits(0);
            let made = message(&project);
            assert!(made.ends_with("Ticket: 1"), "{name}, {args:?}: {made}");
        }
    }
    for args in [&["cherry-pick", "side"][..], &["revert", "HEAD"]] {
        let (project, repo) = forked();
        hook(&repo, "prepare-commit-msg", edit);
        git(&project, args).exits(0);
        let made = message(&project);
        assert!(made.ends_with("Ticket: 1"), "{args:?}: {made}");
    }
    // the next hook reads it in the file it is handed, and the edit of that file is the one taken
    let (project, repo) = ready();
    hook(&repo, "prepare-commit-msg", edit);
    hook(
        &repo,
        "commit-msg",
        "while read -r line; do last=$line; done < \"$1\"\n[ \"$last\" = 'Ticket: 1' ] || exit 1\n\
         echo own > \"$1\"\necho other > .git/COMMIT_EDITMSG",
    );
    git(&project, &["commit", "-m", "x"]).exits(0);
    assert_eq!(message(&project), "own");
}

/// An edit that is no UTF-8 text is said, in either file: the commit is not made without it.
#[test]
fn a_message_a_hook_leaves_in_bytes_that_are_no_text_is_refused() {
    for file in [".git/COMMIT_EDITMSG", "$1"] {
        let (project, repo) = ready();
        let head = repo.sha("HEAD");
        hook(
            &repo,
            "commit-msg",
            &format!("printf 'R\\351sum\\351\\n' > \"{file}\""),
        );
        let refused = git(&project, &["commit", "-m", "x"]).exits(1);
        assert!(
            refused.stdout.contains("the message its hook left"),
            "{}",
            refused.stdout
        );
        assert_eq!(repo.sha("HEAD"), head, "{file}");
    }
}

#[test]
fn a_hook_is_told_the_index_by_gits_name_for_it() {
    for args in EACH_COMMIT {
        let (project, repo) = ready();
        for name in ["pre-commit", "commit-msg", "post-commit"] {
            hook(
                &repo,
                name,
                &format!("echo \"{name} $GIT_INDEX_FILE\" >> .git/noted"),
            );
        }
        git(&project, args).exits(0);
        let noted = noted(&repo);
        assert_eq!(noted.len(), 3, "{args:?}: {noted:?}");
        // a commit that stages something itself has an index of its own until it is made
        let own = args.contains(&"-a") || args.contains(&"--");
        for line in &noted {
            let (name, index) = line.split_once(' ').unwrap();
            if own && name != "post-commit" {
                assert!(index.starts_with('/'), "{args:?}: {line}");
                assert!(index.contains("index.lock"), "{args:?}: {line}");
            } else {
                assert_eq!(index, ".git/index", "{args:?}: {line}");
            }
        }
    }
}

/// `.git/index` is the other repository's own there, as with git.
#[test]
fn a_hook_that_commits_in_another_repository_leaves_this_index_alone() {
    for name in ["pre-commit", "commit-msg", "post-commit"] {
        let (project, repo) = ready();
        let (other, there, _) = committed();
        there.write("theirs.txt", "t\n");
        let binary = quoted_binary();
        hook(
            &repo,
            name,
            &format!(
                "cd '{}' && {binary} git commit --add theirs.txt -m auto >&2",
                other.root().display()
            ),
        );
        git(&project, &["commit", "-m", "x"]).exits(0);
        assert_eq!(subjects(&other), ["auto", "first"], "{name}");
        assert_eq!(files(&other), ["theirs.txt"], "{name}");
        assert_eq!(subjects(&project), ["x", "main", "first"], "{name}");
        assert_eq!(files(&project), ["main.txt"], "{name}");
        assert_eq!(staged(&project), "", "{name}");
    }
}

#[test]
fn a_hook_of_a_commit_of_some_paths_stages_into_that_commit_and_keeps_the_rest_staged() {
    let (project, repo) = ready();
    hook(
        &repo,
        "pre-commit",
        &format!(
            "{binary} git diff --staged --pick '.files[].path' > .git/noted\necho made > made.txt\n\
             {binary} git add made.txt >&2",
            binary = quoted_binary()
        ),
    );
    git(&project, &["commit", "-m", "x", "--", "a.txt"]).exits(0);
    assert_eq!(noted(&repo), ["a.txt"], "the commit's own index");
    assert_eq!(files(&project), ["a.txt", "made.txt"]);
    let both = git(&project, &["commit", "-a", "-m", "x", "--", "a.txt"]).exits(1);
    assert_eq!(both.json()["code"], "invalid_input", "{}", both.stdout);
    assert!(staged(&project).contains("main.txt"), "still staged");
}

/// The tree is settled once `pre-commit` has run: what a message hook stages is for the next commit.
#[test]
fn what_a_message_hook_stages_stays_staged() {
    let (project, repo) = ready();
    hook(
        &repo,
        "commit-msg",
        &format!("{} git add a.txt >&2", quoted_binary()),
    );
    git(&project, &["commit", "-m", "x"]).exits(0);
    assert_eq!(files(&project), ["main.txt"]);
    assert_eq!(staged(&project), "a.txt");
}

/// Whether there is something to commit is asked before the hooks, and no message hook runs where there is not.
#[test]
fn a_commit_of_nothing_is_refused_whatever_its_hook_stages() {
    let (project, repo, first) = committed();
    hook(
        &repo,
        "pre-commit",
        &format!(
            "echo pre >> .git/noted\necho made > made.txt\n{} git add made.txt >&2",
            quoted_binary()
        ),
    );
    hook(&repo, "prepare-commit-msg", "echo prepare >> .git/noted");
    let refused = git(&project, &["commit", "-m", "x"]).exits(1);
    assert!(
        refused.stdout.contains("nothing to commit"),
        "{}",
        refused.stdout
    );
    assert_eq!(repo.sha("HEAD"), first);
    assert_eq!(noted(&repo), ["pre"]);
    assert_eq!(staged(&project), "made.txt");
}

#[test]
fn a_reused_message_is_named_as_typed_and_no_verify_keeps_post_commit() {
    let (project, repo) = ready();
    for name in ["pre-commit", "commit-msg", "post-commit"] {
        hook(&repo, name, &format!("echo {name} >> .git/noted"));
    }
    hook(
        &repo,
        "prepare-commit-msg",
        "echo \"prepare $# $2 $3\" >> .git/noted",
    );
    git(&project, &["commit", "--no-verify", "-C", "side"]).exits(0);
    assert_eq!(noted(&repo), ["prepare 3 commit side", "post-commit"]);
}

const EACH_HOOK: [&str; 6] = [
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "post-merge",
];

#[test]
fn a_merge_a_pick_and_a_revert_run_the_hooks_git_runs() {
    let cases: [(&[&str], &[&str]); 5] = [
        (
            &["merge", "--no-ff", "side"],
            &[
                "pre-merge-commit 0",
                "prepare-commit-msg 2 MERGE_MSG merge",
                "commit-msg 1 MERGE_MSG",
                "post-merge 1 0",
            ],
        ),
        (&["merge", "--squash", "side"], &["post-merge 1 1"]),
        (&["merge", "--no-commit", "side"], &[]),
        (
            &["cherry-pick", "side"],
            &[
                "prepare-commit-msg 2 COMMIT_EDITMSG message",
                "post-commit 0",
            ],
        ),
        (
            &["revert", "HEAD"],
            &[
                "prepare-commit-msg 2 COMMIT_EDITMSG message",
                "post-commit 0",
            ],
        ),
    ];
    for (args, expected) in cases {
        let (project, repo) = forked();
        for name in EACH_HOOK {
            hook(
                &repo,
                name,
                &format!("n=$#\none=${{1##*/}}\necho {name} $n $one $2 >> .git/noted"),
            );
        }
        git(&project, args).exits(0);
        assert_eq!(noted(&repo), expected, "{args:?}");
        assert_eq!(left(&repo), [""; 0], "{args:?}");
    }
    // a fast-forward makes no commit
    let (project, repo) = forked();
    git(&project, &["reset", "--hard", "HEAD~1"]).exits(0);
    hook(&repo, "pre-merge-commit", "exit 1");
    hook(
        &repo,
        "post-merge",
        "read -r from < .git/ORIG_HEAD\necho \"$1 $from\" > .git/noted",
    );
    let from = repo.sha("HEAD");
    git(&project, &["merge", "side"]).exits(0);
    assert_eq!(noted(&repo), [format!("0 {from}")]);
}

#[test]
fn a_hook_edits_the_message_of_a_merge_a_pick_and_a_revert() {
    for (args, taken) in [
        (&["merge", "--no-ff", "side"][..], "Ticket: 1"),
        (&["cherry-pick", "side"], "Ticket: 1"),
        (&["revert", "HEAD"], "Ticket: 1"),
    ] {
        let (project, repo) = forked();
        hook(&repo, "prepare-commit-msg", "echo 'Ticket: 1' >> \"$1\"");
        git(&project, args).exits(0);
        let made = message(&project);
        assert!(made.ends_with(taken), "{args:?}: {made}");
    }
}

/// As git leaves it: applied and staged, for a commit to record or a reset to drop.
#[test]
fn a_hook_that_refuses_a_merge_or_a_pick_leaves_it_in_progress() {
    for (args, name, state) in [
        (
            &["merge", "--no-ff", "side"][..],
            "pre-merge-commit",
            "MERGE_HEAD",
        ),
        (&["merge", "--no-ff", "side"], "commit-msg", "MERGE_HEAD"),
        (
            &["cherry-pick", "side"],
            "prepare-commit-msg",
            "CHERRY_PICK_HEAD",
        ),
        (&["revert", "HEAD"], "prepare-commit-msg", "MERGE_MSG"),
    ] {
        let (project, repo) = forked();
        let head = repo.sha("HEAD");
        hook(&repo, name, "exit 1");
        let refused = git(&project, args).exits(1).json();
        assert_eq!(refused["code"], "hook_refused", "{args:?}: {refused}");
        assert!(
            (refused["suggestion"].as_str().unwrap()).contains("git commit"),
            "{refused}"
        );
        assert_eq!(repo.sha("HEAD"), head);
        assert!(repo.git_dir().join(state).exists(), "{args:?}, {name}");
        assert_ne!(staged(&project), "", "{args:?}, {name}");
        hook(&repo, name, "exit 0");
        git(&project, &["commit", "-m", "concluded"]).exits(0);
        assert!(!repo.git_dir().join(state).exists(), "{args:?}, {name}");
        let parents = git(
            &project,
            &["log", "--max", "1", "--pick", ".commits[0].parents[]"],
        );
        let merge = args[0] == "merge";
        assert_eq!(
            parents.exits(0).stdout.lines().count(),
            if merge { 2 } else { 1 },
            "{args:?}"
        );
    }
}

/// A cherry-pick resolved by hand is still its author's, and one resolved to nothing is refused.
#[test]
fn a_commit_that_concludes_a_pick_keeps_its_author() {
    let (project, repo, _) = committed();
    git(&project, &["switch", "-c", "side"]).exits(0);
    repo.write("a.txt", "theirs\n");
    git(&project, &["commit", "-a", "-m", "side"]).exits(0);
    git(&project, &["switch", "main"]).exits(0);
    repo.write("a.txt", "ours\n");
    git(&project, &["commit", "-a", "-m", "main"]).exits(0);
    let author = || {
        let log = git(
            &project,
            &["log", "--max", "1", "--pick", ".commits[0].author"],
        );
        log.exits(0).stdout
    };
    git(&project, &["cherry-pick", "side"]).exits(1);
    repo.write("a.txt", "ours\n");
    git(&project, &["add", "a.txt"]).exits(0);
    let refused = git(&project, &["commit", "-m", "resolved"]).exits(1);
    assert!(
        refused.stdout.contains("nothing to commit"),
        "{}",
        refused.stdout
    );
    assert!(repo.git_dir().join("CHERRY_PICK_HEAD").exists());
    repo.write("a.txt", "both\n");
    git(&project, &["add", "a.txt"]).exits(0);
    repo.config("[user]\n\tname = Somebody Else\n\temail = e@x");
    git(&project, &["commit", "-m", "resolved"]).exits(0);
    assert!(!author().contains("Somebody Else"), "{}", author());
    git(&project, &["commit", "--allow-empty", "-m", "own"]).exits(0);
    assert!(author().contains("Somebody Else"), "{}", author());
}

/// `core.sharedRepository`: what a verb makes in the git directory is the group's too, a name adding to the umask's
/// mode and an octal value replacing it.
#[test]
fn a_shared_repository_keeps_the_mode_it_asks_for() {
    use std::os::unix::fs::PermissionsExt as _;
    for (asked, file, dir, object) in [
        ("group", 0o660, 0o770, 0o440),
        ("0660", 0o660, 0o770, 0o440),
        ("0600", 0o600, 0o700, 0o400),
    ] {
        let (project, repo, _) = committed();
        repo.config(&format!("[core]\n\tsharedRepository = {asked}"));
        repo.write("a.txt", "shared\n");
        git(&project, &["commit", "-a", "-m", "x"]).exits(0);
        git(&project, &["branch", "create", "deep/new"]).exits(0);
        git(&project, &["merge", "deep/new"]).exits(0);
        let mode = |rel: &str| {
            let meta = std::fs::metadata(repo.git_dir().join(rel)).unwrap();
            meta.permissions().mode() & 0o770
        };
        for rel in [
            "index",
            "refs/heads/main",
            "refs/heads/deep/new",
            "logs/HEAD",
            "ORIG_HEAD",
        ] {
            assert_eq!(mode(rel), file, "{asked}: {rel}");
        }
        assert_eq!(mode("refs/heads/deep"), dir, "{asked}");
        let sha = repo.sha("HEAD");
        let (fan, rest) = sha.split_at(2);
        assert_eq!(mode(&format!("objects/{fan}/{rest}")), object, "{asked}");
    }
}

/// As git: `post-checkout` runs where a verb checked files out, in that worktree, and fails the verb that did its work.
#[test]
fn a_verb_that_checks_files_out_runs_post_checkout() {
    let (project, repo) = forked();
    let (main, side) = (repo.sha("main"), repo.sha("side"));
    let none = "0".repeat(40);
    let common = repo.git_dir().display().to_string();
    let note = |after: &str| {
        let note = format!("echo \"$* ${{PWD##*/}} ${{GIT_DIR-}}\" >> '{common}/noted'{after}");
        hook(&repo, "post-checkout", &note);
    };
    let top = std::fs::canonicalize(project.root()).unwrap();
    let top = top.file_name().unwrap().to_string_lossy().into_owned();
    note("");
    for (args, handed) in [
        (&["switch", "side"][..], format!("{main} {side} 1 {top} ")),
        (&["switch", "main"], format!("{side} {main} 1 {top} ")),
        (&["switch", "-c", "new"], format!("{main} {main} 1 {top} ")),
        (&["restore", "a.txt"], format!("{main} {main} 0 {top} ")),
        (
            &["worktree", "add", "wt", "--branch", "side"],
            format!("{none} {side} 1 wt "),
        ),
    ] {
        git(&project, args).exits(0);
        assert_eq!(noted(&repo), [handed], "{args:?}");
        std::fs::remove_file(repo.git_dir().join("noted")).unwrap();
    }
    // no file of the worktree is checked out
    for args in [
        &["branch", "create", "other"][..],
        &["reset", "--soft", "HEAD"],
    ] {
        git(&project, args).exits(0);
        assert_eq!(noted(&repo), [""; 0], "{args:?}");
    }
    note("; exit 1");
    let refused = git(&project, &["switch", "main"]).exits(1);
    assert_eq!(refused.json()["code"], "hook_refused", "{}", refused.stdout);
    assert!(
        refused.stdout.contains("the files are checked out"),
        "{}",
        refused.stdout
    );
    let on = git(&project, &["head", "--pick", ".branch"]);
    assert_eq!(on.exits(0).stdout.trim(), "main");
}

/// Where the project lets no program run, a verb whose hook runs after its work is refused before it.
#[test]
fn a_hook_that_may_not_run_refuses_the_verb_before_its_work() {
    for (name, args) in [
        ("post-checkout", &["switch", "side"][..]),
        ("post-checkout", &["switch", "-c", "new"]),
        ("post-checkout", &["restore", "a.txt"]),
        (
            "post-checkout",
            &["worktree", "add", "wt", "--branch", "new", "--create"],
        ),
        ("commit-msg", &["merge", "side"]),
        ("prepare-commit-msg", &["cherry-pick", "side"]),
        ("prepare-commit-msg", &["revert", "HEAD"]),
    ] {
        let (project, repo) = forked();
        let project = project.config(|config| config["effects"] = json!({"process": "off"}));
        repo.commit_all("no program runs");
        // a change `restore` would discard; the others ask for a clean tree
        if args[0] == "restore" {
            repo.write("a.txt", "mine\n");
        }
        hook(&repo, name, "exit 0");
        let state = || {
            let status = git(&project, &["status"]).exits(0).answer();
            (
                status,
                repo.sha("HEAD"),
                left(&repo),
                repo.git_dir().join("refs/heads/new").exists(),
            )
        };
        let was = state();
        let refused = git(&project, args).exits(1);
        assert_eq!(
            refused.json()["code"],
            "E090",
            "{args:?} {}",
            refused.stdout
        );
        assert_eq!(state(), was, "{args:?}");
        assert!(!project.root().join("wt").exists());
    }
}
