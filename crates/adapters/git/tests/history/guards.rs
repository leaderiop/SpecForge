//! What the sources of this crate may not do, read from the sources.

use std::path::Path;

/// Every source of the crate, whole but for its comments, and its path from `src`: its tests and `testing.rs` too, for what
/// is passed over is where a call goes unseen (D-38(6)).
fn sources() -> Vec<(String, Vec<String>)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut folders, mut out) = (vec![src.clone()], Vec::new());
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let at = entry.unwrap().path();
            if at.is_dir() {
                folders.push(at);
                continue;
            }
            let name = at.strip_prefix(&src).unwrap();
            let name = name
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            let text = std::fs::read_to_string(&at).unwrap();
            let code = (text.lines())
                .map(|line| line.split("//").next().unwrap_or_default().to_string())
                .collect();
            out.push((name, code));
        }
    }
    assert!(out.len() > 25, "the sources were read");
    out
}

/// Whether `name` is a source of the door.
fn door(name: &str) -> bool {
    name == "files.rs" || name.starts_with("files/")
}

/// D-37(1): every write to the worktree goes through `files`. libgit2's own checkout, stash and reset compare by
/// themselves, and delete what the verb never named.
#[test]
fn nothing_goes_round_the_door() {
    const ITS_OWN: [&str; 14] = [
        "checkout_",
        "CheckoutBuilder",
        "stash_save",
        "stash_apply",
        ".stash_pop(",
        ".reset(",
        "reset_default",
        ".merge(",
        ".cherrypick(",
        ".revert(",
        "RepoBuilder",
        ".worktree(",
        "WorktreePruneOptions",
        "set_workdir",
    ];
    let mut round = Vec::new();
    for (name, code) in sources().iter().filter(|(name, _)| !door(name)) {
        for (n, line) in code.iter().enumerate() {
            for call in ITS_OWN.iter().filter(|call| line.contains(**call)) {
                round.push(format!("{name}:{}: {call}", n + 1));
            }
        }
    }
    // the comparison reads the worktree through a second handle, and writes nothing
    round.retain(|found| !(found.starts_with("comparing.rs:") && found.ends_with("set_workdir")));
    assert_eq!(round, [""; 0]);
}

/// D-38(6): nor is a file of the worktree written, moved or removed by hand outside the door. What the rest of the crate
/// writes is the git directory's, and the folders a new worktree goes into: each file's calls are counted here, so a new
/// one is looked at.
#[test]
fn no_source_outside_the_door_writes_a_file_of_the_worktree() {
    const WRITES: [&str; 15] = [
        "fs::write(",
        "fs::remove_",
        "fs::rename(",
        "fs::create_dir",
        "fs::copy(",
        "fs::set_permissions(",
        "fs::hard_link(",
        "fs::soft_link(",
        "fs::symlink(",
        "windows::fs::symlink_",
        "File::create",
        "File::options(",
        "OpenOptions::",
        ".set_modified(",
        ".set_len(",
    ];
    /// How many of them each source has, and what they write.
    const KNOWN: [(&str, usize, &str); 8] = [
        (
            "branching.rs",
            3,
            "the folders above a new worktree or a clone",
        ),
        ("head.rs", 3, "ORIG_HEAD and HEAD's reflog"),
        ("held.rs", 13, "the index's lock, and the copy beside it"),
        (
            "merging.rs",
            4,
            "MERGE_MSG and its like, the sequencer's state",
        ),
        ("racy/tests.rs", 2, "a test's own repository"),
        ("shared.rs", 1, "the modes of a shared git directory"),
        (
            "testing.rs",
            18,
            "the repositories tests make, which no product code reads",
        ),
        ("write.rs", 1, "the files of a merge that is concluded"),
    ];
    let mut found = Vec::new();
    for (name, code) in sources().iter().filter(|(name, _)| !door(name)) {
        let calls: usize = (code.iter())
            .map(|line| WRITES.iter().filter(|call| line.contains(**call)).count())
            .sum();
        let known = KNOWN.iter().find(|(known, ..)| known == name);
        if calls != known.map_or(0, |(_, calls, _)| *calls) {
            found.push(format!("{name}: {calls} direct writes"));
        }
    }
    assert_eq!(found, [""; 0]);
}

/// Every object is written by libgit2 (`write::stored`): what gix leaves of a write that is killed, `git gc` never
/// clears. The one blob gix is handed, by a diff, goes to memory; the repositories tests make are gix's.
#[test]
fn no_object_is_written_by_gix() {
    let mut written = Vec::new();
    for (name, code) in sources() {
        if (code.iter()).any(|line| line.contains(".write_object(") || line.contains(".commit_as("))
        {
            written.push(name);
        }
    }
    assert_eq!(written, ["testing.rs"]);
}
