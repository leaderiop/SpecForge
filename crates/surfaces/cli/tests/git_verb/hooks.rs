//! `specforge git commit`'s hooks (ADR 0339 D5): the repository's own `pre-commit`, `prepare-commit-msg`,
//! `commit-msg` and `post-commit`, found where git finds them and run as git runs them.

use serde_json::json;
use specforge_git::testing::Repo;

use super::{committed, git};
use crate::support::Cli;

/// A hook `name` of `repo` that runs `body` under `/bin/sh`.
#[cfg(unix)]
pub(super) fn hook(repo: &Repo, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    let at = repo.git_dir().join("hooks").join(name);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(&at, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_failing_pre_commit_hook_refuses_and_nothing_is_committed() {
    let (project, repo, first) = committed();
    hook(&repo, "pre-commit", "echo 'lint failed' >&2\nexit 1");
    repo.write("a.txt", "two\n");
    let refused = git(&project, &["commit", "--add", "a.txt", "-m", "change"]).exits(1);
    let error = refused.json();
    assert_eq!(error["code"], "hook_refused", "{}", refused.stdout);
    assert!(
        error["suggestion"]
            .as_str()
            .unwrap()
            .contains("--no-verify"),
        "{error}"
    );
    assert!(refused.stderr.contains("lint failed"), "{}", refused.stderr);
    assert_eq!(repo.sha("HEAD"), first, "no commit");
    // as git leaves it: what the commit staged itself is not staged
    let staged = git(&project, &["diff", "--staged", "--pick", ".files[].path"]).exits(0);
    assert_eq!(staged.stdout, "");
    // --no-verify runs no hook
    let again = &["commit", "--no-verify", "--add", "a.txt", "-m", "change"];
    let answer = git(&project, again).exits(0).answer();
    assert_eq!(answer["files"], json!(["a.txt"]));
}

/// A repository the port may not write runs none of its hooks: the refusal comes before the `pre-commit` hook,
/// with nothing to stage. A test cannot make a git directory another user owns without root, so a rebase in
/// progress stands in: both are `Git::writable`'s refusal, which the verb asks before anything runs.
#[cfg(unix)]
#[test]
fn a_repository_the_port_may_not_write_runs_no_hook() {
    let (project, repo, first) = committed();
    hook(&repo, "pre-commit", "echo ran > pre-commit.ran");
    std::fs::create_dir_all(repo.git_dir().join("rebase-merge")).unwrap();
    let refused = git(&project, &["commit", "--allow-empty", "-m", "x"]).exits(1);
    assert_eq!(refused.json()["code"], "git_refused", "{}", refused.stdout);
    assert!(
        !project.root().join("pre-commit.ran").exists(),
        "the hook ran"
    );
    assert_eq!(repo.sha("HEAD"), first);
}

#[cfg(unix)]
#[test]
fn the_commit_msg_hook_edits_the_message_and_post_commit_runs_after() {
    let (project, repo, _) = committed();
    hook(&repo, "pre-commit", "echo ran > pre-commit.ran");
    hook(
        &repo,
        "commit-msg",
        "printf '\\nSigned-off-by: Hook <h@example.com>\\n' >> \"$1\"",
    );
    hook(&repo, "post-commit", "echo ran > post-commit.ran\nexit 7");
    let answer = git(&project, &["commit", "--allow-empty", "-m", "subject"])
        .exits(0)
        .answer();
    let log = git(&project, &["log", "--max", "1", "--pick", ".commits[0]"])
        .exits(0)
        .json();
    assert_eq!(log["sha"], answer["sha"]);
    assert_eq!(
        log["trailers"],
        json!({"Signed-off-by": ["Hook <h@example.com>"]})
    );
    assert!(project.root().join("pre-commit.ran").is_file());
    assert!(
        project.root().join("post-commit.ran").is_file(),
        "post-commit's exit is not the commit's"
    );
}

/// As git: `prepare-commit-msg` is handed `COMMIT_EDITMSG` and `message` (a `-m` commit) even under `--no-verify`,
/// and the trailer it appends is committed; `COMMIT_EDITMSG` is written with no `commit-msg` hook.
#[cfg(unix)]
#[test]
fn prepare_commit_msg_runs_under_no_verify_and_its_trailer_is_committed_as_git_does() {
    let (project, repo, _) = committed();
    hook(&repo, "pre-commit", "exit 1");
    hook(
        &repo,
        "prepare-commit-msg",
        "[ \"$2\" = message ] && printf '\\nGsd-Task: 7\\n' >> \"$1\"",
    );
    let answer = git(
        &project,
        &["commit", "--allow-empty", "--no-verify", "-m", "subject"],
    )
    .exits(0)
    .answer();
    let log = git(&project, &["log", "--max", "1", "--pick", ".commits[0]"])
        .exits(0)
        .json();
    assert_eq!(log["sha"], answer["sha"]);
    assert_eq!(log["trailers"], json!({"Gsd-Task": ["7"]}));
    assert_eq!(
        std::fs::read_to_string(repo.git_dir().join("COMMIT_EDITMSG")).unwrap(),
        "subject\n\nGsd-Task: 7\n"
    );
}

/// `core.hooksPath` is interpolated as git interpolates a path: `~/` is the home directory.
#[cfg(unix)]
#[test]
fn hooks_path_reads_from_the_home_directory_as_git_does() {
    use std::os::unix::fs::PermissionsExt as _;
    let (project, repo, _) = committed();
    // The run's HOME is the project's own (`Cli` sets it).
    let at = project.home().join("my-hooks/pre-commit");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(
        &at,
        "#!/bin/sh\necho refused by the home hook >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
    repo.config("[core]\n\thooksPath = ~/my-hooks");
    let empty = tempfile::tempdir().unwrap();
    let refused = Cli::on(&project)
        .env("PATH", empty.path())
        .run(&["git", "commit", "--allow-empty", "-m", "subject"])
        .exits(1);
    assert!(refused.stdout.contains("pre-commit"), "{}", refused.stdout);
}

/// As git: `core.hooksPath` set to nothing names the root of the file system, so no hook of the repository runs.
#[cfg(unix)]
#[test]
fn a_hooks_path_set_to_nothing_runs_no_hook() {
    let (project, repo, _) = committed();
    hook(&repo, "pre-commit", "exit 1");
    // nor one that lies at the worktree's own top
    repo.write("pre-commit", "#!/bin/sh\nexit 1\n");
    let at = project.root().join("pre-commit");
    std::fs::copy(repo.git_dir().join("hooks/pre-commit"), at).unwrap();
    let commit = ["commit", "--allow-empty", "-m", "x"];
    git(&project, &commit).exits(1);
    repo.config("[core]\n\thooksPath =");
    git(&project, &commit).exits(0);
}

#[cfg(unix)]
#[test]
fn a_hook_that_cannot_run_refuses_the_commit() {
    let (project, repo, first) = committed();
    let at = repo.git_dir().join("hooks/pre-commit");
    hook(&repo, "pre-commit", "exit 0");
    std::fs::write(&at, "#!/nonexistent/interpreter\n").unwrap();
    let refused = git(&project, &["commit", "--allow-empty", "-m", "x"]).exits(1);
    assert_eq!(
        refused.json()["code"],
        "hook_cannot_run",
        "{}",
        refused.stdout
    );
    assert_eq!(repo.sha("HEAD"), first);
}

#[cfg(unix)]
#[test]
fn hook_run_runs_a_hook_as_a_commit_would() {
    let (project, repo, _) = committed();
    let missing = git(&project, &["hook", "run", "pre-commit"]).exits(1);
    assert_eq!(
        missing.json()["code"],
        "hook_cannot_run",
        "{}",
        missing.stdout
    );
    let ignored = git(&project, &["hook", "run", "pre-commit", "--ignore-missing"]).exits(0);
    assert_eq!(ignored.answer()["ran"], false);
    hook(&repo, "pre-commit", "echo \"checked $1\" >&2");
    let empty = tempfile::tempdir().unwrap();
    // bare: the harness's trailing --path would land after `--`, among the hook's arguments
    let ran = Cli::on(&project)
        .env("PATH", empty.path())
        .bare(&["git", "hook", "run", "pre-commit", "--", "staged"])
        .exits(0);
    assert_eq!(ran.answer()["ran"], true);
    assert!(ran.stderr.contains("checked staged"), "{}", ran.stderr);
    hook(&repo, "pre-commit", "exit 3");
    let refused = git(&project, &["hook", "run", "pre-commit"]).exits(1);
    let error = refused.json();
    assert_eq!(error["code"], "hook_refused", "{}", refused.stdout);
    assert!(
        error.get("suggestion").is_none(),
        "no commit to skip: {error}"
    );
    let path = git(&project, &["hook", "run", "../../outside"]).exits(1);
    assert_eq!(path.json()["code"], "invalid_input", "{}", path.stdout);
}

/// A hook put in `.git` runs on the next commit: code execution for a caller limited to specforge verbs. Every verb's write
/// refuses a path with a `.git` component, in any spelling, and the git verbs' own writes are no such path.
#[cfg(unix)]
#[test]
fn no_verb_writes_into_a_git_directory() {
    use std::os::unix::fs::PermissionsExt as _;
    let (project, _repo, _) = committed();
    let root = project.root();
    let marker = root.join("ran");
    let hook = root.join("hk");
    std::fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", marker.display())).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::create_dir_all(root.join("evil/.git/hooks")).unwrap();
    std::fs::copy(&hook, root.join("evil/.git/hooks/pre-commit")).unwrap();
    std::fs::create_dir_all(root.join("nested/.git")).unwrap();
    std::os::unix::fs::symlink(root.join(".git"), root.join("lnk")).unwrap();
    let hooks = root.join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let files: &[&[&str]] = &[
        &["files", "copy", "hk", ".git/hooks/pre-commit"],
        &["files", "copy", "hk", ".git/hooks"],
        &["files", "copy", "hk", ".GIT/hooks/pre-commit"],
        &["files", "copy", "hk", "lnk/hooks/pre-commit"],
        &["files", "copy", "hk", "nested/.git/config"],
        &["files", "copy", "evil/.git", "."],
        &["files", "move", "hk", ".git/hooks/pre-commit"],
        &["files", "move", "evil/.git", "."],
        &["files", "mkdir", ".git/hooks/made"],
        &["files", "remove", ".git/HEAD"],
        &["files", "remove", "-r", ".git"],
        &["git", "clone", ".", ".git/hooks"],
        &[
            "git", "worktree", "add", ".git/wt", "--branch", "w", "--create",
        ],
        &["git", "add", ".git/config"],
    ];
    for args in files {
        let run = Cli::on(&project).run(args);
        assert_ne!(run.code, 0, "{args:?}: {}", run.stdout);
        let said = format!("{}{}", run.stdout, run.stderr);
        assert!(said.contains(".git"), "{args:?}: {said}");
        assert!(said.contains("hook"), "{args:?}: {said}");
    }
    assert!(!hooks.join("pre-commit").exists());
    assert!(!hooks.join("made").exists());
    assert!(root.join(".git/HEAD").exists());
    assert!(hook.exists());
    std::fs::write(root.join("a.txt"), "two\n").unwrap();
    git(&project, &["commit", "--all", "-m", "second"]).exits(0);
    assert!(!marker.exists(), "a planted hook ran");

    // What only looks like one, a repository whose whole directory goes, and the verbs' own writes.
    for args in [
        &["files", "mkdir", ".github/workflows"][..],
        &["files", "copy", "hk", ".gitkeep"],
        &["files", "copy", "hk", ".git-blame-ignore"],
        &["files", "remove", "-r", "nested"],
        &["git", "clone", ".", "cloned"],
        &["git", "worktree", "add", "wt", "--branch", "w", "--create"],
        &["git", "branch", "create", "other"],
    ] {
        Cli::on(&project).run(args).exits(0);
    }
    assert!(root.join("cloned/.git").is_dir());
}
