//! What a file a verb writes into the worktree is on the disk: its mode by the umask, as git makes one.

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use specforge_git::testing::Repo;

use super::hooks::hook;
use super::{committed, git};
use crate::support::Cli;

fn mode(at: &Path) -> u32 {
    let meta = at.metadata().unwrap_or_else(|e| panic!("{at:?}: {e}"));
    meta.permissions().mode() & 0o777
}

/// Outside Windows `logs\out` is one file and `logs/out` another: a verb acts on the one that was typed.
#[test]
fn a_path_typed_with_a_backslash_is_the_file_of_that_name() {
    const NAME: &str = "logs\\out";
    let (project, repo, _) = committed();
    repo.write("logs/out", "in the folder\n")
        .write(NAME, "by name\n");
    repo.commit_all("both");
    let read = |rel: &str| std::fs::read_to_string(repo.dir().join(rel)).ok();
    let both = || {
        repo.write("logs/out", "MINE\n").write(NAME, "edited\n");
    };
    let staged = |args: &[&str]| {
        let args = [&["diff", "--pick", ".files[].path"], args].concat();
        git(&project, &args).exits(0).stdout
    };
    both();
    git(&project, &["restore", "--", NAME]).exits(0);
    assert_eq!(read(NAME).as_deref(), Some("by name\n"));
    assert_eq!(read("logs/out").as_deref(), Some("MINE\n"));
    both();
    git(&project, &["add", "--", NAME]).exits(0);
    assert_eq!(staged(&["--staged"]), format!("{NAME}\n"));
    let of_one = ["log", "--pick", ".commits[].subject", "--", NAME];
    assert_eq!(git(&project, &of_one).exits(0).stdout, "both\n");
    let committed = git(&project, &["commit", "-m", "one", "--", NAME]).exits(0);
    assert_eq!(committed.answer()["files"], serde_json::json!([NAME]));
    let removed = git(&project, &["rm", "--force", "--", NAME]).exits(0);
    assert!(removed.stdout.contains(r"logs\\out"), "{}", removed.stdout);
    assert_eq!(read(NAME), None);
    assert_eq!(read("logs/out").as_deref(), Some("MINE\n"));
    // what is not there is said by the name that was typed
    let absent = git(&project, &["restore", "--", "logs\\no"]).exits(1);
    assert!(absent.stdout.contains(r"logs\\no"), "{}", absent.stdout);
}

/// As git: a name is read in the case it was typed in, whatever case the disk has it in. `restore -s side d/x` is their
/// `d/x`, and our `D/x` is not one their side deleted. What is left out is left out in any case.
#[test]
fn a_name_is_read_in_the_case_it_was_typed_in() {
    let (project, repo, first) = committed();
    repo.write("d/x", "theirs\n");
    let side = repo.commit_all("side");
    repo.branch("side", &side);
    repo.set_ref("refs/heads/main", &first);
    std::fs::remove_dir_all(repo.dir().join("d")).unwrap();
    repo.write("D/x", "ours\n");
    repo.commit_all("main");
    if !repo.dir().join("d/x").exists() {
        return; // a disk that tells the two apart
    }
    let read = |rel: &str| std::fs::read_to_string(repo.dir().join(rel)).ok();
    git(&project, &["restore", "--source", "side", "--", "d/x"]).exits(0);
    assert_eq!(read("D/x").as_deref(), Some("theirs\n"));
    git(&project, &["restore", "--", "d/x"]).exits(1);
    git(&project, &["rm", "--force", "--", "d/x"]).exits(1);
    assert_eq!(read("D/x").as_deref(), Some("theirs\n"));
    git(&project, &["add", "--all", "--except", "d/x"]).exits(0);
    let staged = git(&project, &["diff", "--staged", "--pick", ".files[].path"]).exits(0);
    assert!(!staged.stdout.contains("D/x"), "{}", staged.stdout);
    git(&project, &["restore", "--", "D/x"]).exits(0);
    assert_eq!(read("D/x").as_deref(), Some("ours\n"));
}

/// A folder with a backslash in its name is a folder: its hooks are where they are.
#[test]
fn the_hooks_of_a_repository_under_a_backslash_run() {
    let (project, ..) = committed();
    let at = project.root().join("a\\b");
    std::fs::create_dir(&at).unwrap();
    let repo = Repo::init(&at);
    repo.write(
        "specforge.json",
        std::fs::read(project.root().join("specforge.json")).unwrap(),
    )
    .write("a.txt", "one\n");
    repo.commit_all("first");
    hook(&repo, "pre-commit", "echo ran > .git/ran");
    repo.write("a.txt", "two\n");
    let run = Cli::on(&project).in_dir(&at);
    run.bare(&["git", "commit", "-a", "-m", "second"]).exits(0);
    assert!(at.join(".git/ran").exists());
    let answer = run.bare(&["git", "repo"]).exits(0).answer();
    let top = answer["top"].as_str().unwrap();
    assert!(top.ends_with("/a\\b"), "{top}");
    let hook = ["git", "hook", "run", "pre-commit"];
    let _ = std::fs::remove_file(at.join(".git/ran"));
    run.bare(&hook).exits(0);
    assert!(at.join(".git/ran").exists());
}

/// A team's shared checkout runs with umask 002: its group writes what a verb made, as with git.
#[test]
fn a_file_a_verb_writes_takes_the_modes_of_the_umask() {
    for (umask, file, run, folder) in [
        ("002", 0o664, 0o775, 0o775),
        ("022", 0o644, 0o755, 0o755),
        ("077", 0o600, 0o700, 0o700),
    ] {
        for verb in [
            "switch side",
            "merge side -m both",
            "cherry-pick side",
            "reset --hard side --yes",
            "worktree add wt --branch side",
        ] {
            let (project, repo, first) = committed();
            repo.write("new/deep/in.txt", "in\n")
                .write("new/run.sh", "#!/bin/sh\n");
            let script = repo.dir().join("new/run.sh");
            std::fs::set_permissions(&script, Permissions::from_mode(0o755)).unwrap();
            repo.commit_all("side work");
            git(&project, &["branch", "create", "side"]).exits(0);
            git(&project, &["reset", "--hard", &first, "--yes"]).exits(0);
            assert!(!repo.dir().join("new").exists());
            let line = format!("umask {umask}; exec specforge git {verb}");
            Cli::on(&project).line(&line).exits(0);
            let top = match verb.starts_with("worktree") {
                true => repo.dir().join("wt"),
                false => repo.dir().to_path_buf(),
            };
            let made = ["new/deep/in.txt", "new/run.sh", "new", "new/deep"];
            let modes = made.map(|path| mode(&top.join(path)));
            assert_eq!(modes, [file, run, folder, folder], "{umask}: {verb}");
        }
    }
}

/// A file that cannot go is said on stderr and stays, as in git: one line, whatever the name of the file holds.
#[test]
fn a_file_that_stays_is_said_in_one_line_that_acts_on_no_terminal() {
    const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
    let (project, repo, first) = committed();
    let name = format!("shut/x\u{1b}[31m\u{202e}\nerror: {KEY}");
    repo.write("b.txt", "b\n").write(&name, "x\n");
    repo.commit_all("more");
    repo.branch("side", &first);
    let shut = repo.dir().join("shut");
    let mode = |mode| std::fs::set_permissions(&shut, Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    if std::fs::write(shut.join("probe"), "").is_ok() {
        return; // the superuser writes anywhere
    }
    let run = git(&project, &["switch", "side"]);
    mode(0o755);
    let run = run.exits(0);
    assert!(repo.dir().join(&name).is_file() && !repo.dir().join("b.txt").exists());
    let said = run.stderr.trim_end_matches('\n');
    assert!(
        said.contains(r"shut/x\u{1b}[31m\u{202e}\nerror: "),
        "{said:?}"
    );
    assert!(!said.contains(|c: char| c.is_control()), "{said:?}");
    assert!(
        !said.contains(KEY) && !said.contains('\u{202e}'),
        "{said:?}"
    );
}
