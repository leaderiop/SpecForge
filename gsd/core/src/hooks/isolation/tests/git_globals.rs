//! Ported from gsd-core v1.24.0 tests/worktree-safety.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The block `git-cmd.js #5821 global options before the subcommand`. Upstream's `isGitSubcommand` is git-cmd.js's walk
//! over git's global options; here the commit fact and the guards walk them with `secrets/grammar.rs`'s
//! `git_subcommand`, which these cases drive on git's words after its name. `extractBranchArgument` has no counterpart
//! (a branch is git's answer, not a parse), so the cases that ask only it are skipped and the others assert the walk.

use crate::hooks::secrets::grammar::git_subcommand;

/// Where `sub` stands among `git`'s words, `line` split at spaces (the cases quote nothing).
fn at(line: &str, sub: &str) -> Option<usize> {
    let words: Vec<&str> = line.split(' ').collect();
    assert_eq!(words[0], "git", "{line}");
    git_subcommand(&words[1..], sub)
}

/// The cases of the block this module runs, each asserted where it is written.
pub(super) fn git_globals_ported(port: &mut impl FnMut(&str)) {
    let spellings: [&[&str]; 5] = [
        &["--no-advice"],
        &["--config-env=k=V"],
        &["--config-env", "k=V"],
        &["--attr-source=HEAD"],
        &["--attr-source", "HEAD"],
    ];
    for opt in spellings {
        let line = opt.join(" ");
        assert_eq!(
            at(&format!("git {line} commit -m x"), "commit"),
            Some(opt.len()),
            "{line}"
        );
        assert_eq!(at(&format!("git {line} push"), "commit"), None, "{line}");
    }
    port("commit is recognised after ${opt.join(' ')}");
    port("push is not commit after ${opt.join(' ')}");

    assert!(
        at(
            "git --no-pager --no-advice --config-env k=V --attr-source HEAD -C d commit -m x",
            "commit"
        )
        .is_some()
    );
    port("the three options combine with each other and with existing options");

    assert_eq!(at("git --config-env", "commit"), None);
    assert_eq!(at("git --attr-source", "commit"), None);
    port("an argument-taking option with no argument does not throw");

    // upstream's property draws up to six options; every sequence of up to four, in any order and either spelling,
    // is walked here
    let options: [&[&str]; 7] = [
        &["--no-advice"],
        &["--no-pager"],
        &["--config-env=k=V"],
        &["--config-env", "k=V"],
        &["--attr-source=HEAD"],
        &["--attr-source", "HEAD"],
        &["-C", "d"],
    ];
    let mut level: Vec<Vec<&str>> = vec![Vec::new()];
    let mut sequences = level.clone();
    for _ in 0..4 {
        level = level
            .iter()
            .flat_map(|s| {
                options.iter().map(move |o| {
                    let mut s = s.clone();
                    s.extend_from_slice(o);
                    s
                })
            })
            .collect();
        sequences.extend(level.iter().cloned());
    }
    assert_eq!(sequences.len(), 1 + 7 + 49 + 343 + 2401);
    for globals in &sequences {
        let mut words = globals.clone();
        words.extend(["commit", "-m", "x"]);
        assert_eq!(
            git_subcommand(&words, "commit"),
            Some(globals.len()),
            "{globals:?}"
        );
    }
    port("property: the options in any order, either spelling, still reach commit");
}
