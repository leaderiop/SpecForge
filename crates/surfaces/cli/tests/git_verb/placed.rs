//! What a file a verb writes into the worktree is on the disk: its mode by the umask, as git makes one.

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use super::{committed, git};
use crate::support::Cli;

fn mode(at: &Path) -> u32 {
    let meta = at.metadata().unwrap_or_else(|e| panic!("{at:?}: {e}"));
    meta.permissions().mode() & 0o777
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
