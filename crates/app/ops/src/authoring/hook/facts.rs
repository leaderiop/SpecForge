//! What a hook is told that its sandbox cannot read (ADR 0292): the paths its tool names with what the disk says of
//! them, a shell tool's command as words, and the commit a `git commit` makes.

use std::path::{Path, PathBuf};

use serde_json::Value;
use specforge_common::slashed;
use specforge_effects::git::{Git, Located, locate_within};
use specforge_protocol_types::{CommitFact, GitFacts, PathFact, shell};

use crate::host::{HostHookEvent, ToolUse};

/// The secret guard's grammar (`@gsd/core`'s `secrets/grammar.rs` and its wrapper table `secrets/wrappers.rs`),
/// compiled here as modules of this one: the commit fact and the guard read the same words one way.
#[path = "../../../../../../gsd/core/src/hooks/secrets/grammar.rs"]
#[expect(
    dead_code,
    reason = "`ShellArgs::stdin`: a shell's script read from its input holds no words here; \
              `GIT_GLOBAL_EQUALS_FORM_OPTIONS`: the commit fact reads any `--opt=value` as one word"
)]
mod grammar;
#[path = "../../../../../../gsd/core/src/hooks/secrets/wrappers.rs"]
#[expect(
    dead_code,
    reason = "`Wrapper::shell` names the options that start a shell reading its input, which holds no command's words here"
)]
mod table;
mod wrappers;

use crate::shells::{is_shell, program};
use grammar::{git_subcommand, shell_scripts};
use wrappers::{Runs, runs};

/// The paths a tool's call names: the ones its input's members do ([`named`]) and each file its patch does
/// ([`patch::texts_of`](super::patch::texts_of)).
pub fn path_names(tool: &ToolUse) -> Vec<String> {
    let mut out = named(&tool.input);
    let patches = super::patch::texts_of(tool);
    out.extend(patches.into_iter().flat_map(super::patch::paths));
    out
}

/// The paths a tool's input names by a member: `file_path`, `path`, `notebook_path` and each of `paths`.
pub fn named(input: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["file_path", "path", "notebook_path"] {
        if let Some(path) = input.get(key).and_then(Value::as_str) {
            out.push(path.to_string());
        }
    }
    if let Some(paths) = input.get("paths").and_then(Value::as_array) {
        out.extend(paths.iter().filter_map(Value::as_str).map(str::to_string));
    }
    out
}

/// Where the paths an event names are read from: the folder it happened in, for the project at `root`.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub root: &'a Path,
    /// The folder of a linked worktree that stands for `root`: a path in it is the same path of `root`.
    pub worktree: Option<&'a Path>,
    pub cwd: &'a Path,
}

impl<'a> Place<'a> {
    /// Where `event` happened; one that names no folder happened at `root`.
    pub fn of(event: &'a HostHookEvent, root: &'a Path) -> Self {
        Place {
            root,
            worktree: event.worktree.as_deref(),
            cwd: event.cwd.as_deref().map_or(root, Path::new),
        }
    }

    /// Where `path` is on the disk: made absolute against the folder and walked link by link, so a link is followed
    /// before a `..` after it (ADR 0335).
    pub fn landing(&self, path: &str) -> PathBuf {
        specforge_effects::RealFs::landing(&self.cwd.join(path))
    }

    /// `path` from the project's root with `/`, when it lies inside.
    pub fn key(&self, path: &str) -> Option<String> {
        self.inside(path).map(|(_, key)| key)
    }

    /// [`Self::key`], and the folder it is from: the worktree's file and the main checkout's are two files of one key.
    pub fn inside(&self, path: &str) -> Option<(&'a Path, String)> {
        let landed = self.landing(path);
        (self.worktree.into_iter().chain([self.root])).find_map(|base| {
            let real = std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
            let rel = landed.strip_prefix(&real).ok()?;
            Some((base, slashed(rel)))
        })
    }
}

/// The fact about each path of `names`, `content` the text the call writes. `spec_root` is the spec directory relative to
/// the project's root (empty: the root).
pub fn path_facts(
    place: Place<'_>,
    spec_root: &str,
    names: Vec<String>,
    content: Option<&str>,
) -> Vec<PathFact> {
    let new_bytes = content.map(|c| c.len() as u64);
    names
        .into_iter()
        .map(|name| match place.key(&name) {
            Some(rel) => {
                let landed = place.landing(&name);
                let meta = std::fs::metadata(&landed).ok().filter(|m| m.is_file());
                let in_spec_root = spec_root.is_empty()
                    || rel == spec_root
                    || rel.starts_with(&format!("{spec_root}/"));
                PathFact {
                    real: landed.to_string_lossy().into_owned(),
                    path: rel,
                    in_project: true,
                    in_spec_root,
                    exists: meta.is_some(),
                    bytes: meta.map(|m| m.len()),
                    new_bytes,
                    ..PathFact::default()
                }
            }
            None => PathFact {
                real: place.landing(&name).to_string_lossy().into_owned(),
                path: name,
                in_project: false,
                in_spec_root: false,
                exists: false,
                bytes: None,
                new_bytes,
                ..PathFact::default()
            },
        })
        .collect()
}

/// What git says of the repository `cwd` is in (ADR 0320), held to `roots` ([`locate_within`]): none outside one, and
/// why when git cannot be asked (the hook is told so). `status` adds the typed status; a branch git cannot give is
/// empty, a status it cannot give is none.
pub fn git(
    history: &dyn Git,
    cwd: &Path,
    roots: &[PathBuf],
    status: bool,
) -> Result<Option<GitFacts>, String> {
    let place = match locate_within(history, cwd, roots) {
        Located::Repo(place) => place,
        Located::NotARepository => return Ok(None),
        Located::Unavailable(why) => return Err(why),
    };
    Ok(Some(GitFacts {
        toplevel: place.toplevel.to_string_lossy().into_owned(),
        git_dir: place.git_dir.to_string_lossy().into_owned(),
        branch: history.branch(&place).unwrap_or_default(),
        status: if status {
            history.status(&place).ok()
        } else {
            None
        },
    }))
}

/// For a path outside the project, the repository it is in and whether it is inside a `.git` directory (ADR 0320).
// shortcut: `in_git_dir` is by name, so a `--separate-git-dir` repository's directory is not seen; upgrade when a
// hook needs it.
pub fn outside_git(history: &dyn Git, fact: &mut PathFact, roots: &[PathBuf]) {
    let real = Path::new(&fact.real);
    fact.in_git_dir = real.components().any(|c| c.as_os_str() == ".git");
    if let Some(Located::Repo(place)) = real
        .ancestors()
        .find(|a| a.is_dir())
        .map(|d| locate_within(history, d, roots))
    {
        fact.toplevel = Some(place.toplevel.to_string_lossy().into_owned());
    }
}

/// The words of a shell tool's `command`; none when the tool has none or it cannot be read as shell.
pub fn shell_words(input: &Value) -> Option<Vec<String>> {
    shell::words(input.get("command")?.as_str()?).ok()
}

/// A shell tool's command split at its control operators, each command its words; none when it cannot be read.
pub fn shell_commands(input: &Value) -> Vec<Vec<String>> {
    input
        .get("command")
        .and_then(Value::as_str)
        .and_then(|line| shell::commands(line).ok())
        .unwrap_or_default()
}

/// The `git commit` a command line makes: its message (`-m` or `--message`, alone or in a cluster of short options such
/// as `-am`) and whether it amends; none when no command of the line is a commit. A message the commit takes from
/// elsewhere (`-F`, `-C`, `-c`, `--fixup`, `--squash`, the editor) is none, not empty.
// shortcut: `git commit` is found by its words (the wrappers of the secret guard's table walked with their options,
// git's global options skipped, a shell's `-c` script and env's `-S` string read, three deep); an alias, a script file,
// `xargs` and a command a variable holds are not seen, and the cleanup mode a git config sets is not read. Upgrade
// when a commit hook must judge those.
pub fn commit(input: &Value) -> Option<CommitFact> {
    commit_of_line(input.get("command")?.as_str()?, 0)
}

fn commit_of_line(line: &str, depth: usize) -> Option<CommitFact> {
    let commands = shell::commands(line).ok()?;
    commands
        .iter()
        .find_map(|words| commit_of_words(words, depth))
}

/// The commit one command's words make: git's, or one in the script a shell they start runs, or in the words env
/// splits, `depth` such readings deep.
fn commit_of_words(words: &[String], depth: usize) -> Option<CommitFact> {
    let scripts = |args: &[String]| {
        shell_scripts(args)
            .into_iter()
            .filter(|_| depth < 3)
            .find_map(|script| commit_of_line(&script, depth + 1))
    };
    match runs(words) {
        Runs::Command(at) => {
            if program(&words[at]) == "git" {
                commit_args(&words[at + 1..]).map(|(globals, args)| commit_fact(globals, args))
            } else if is_shell(&words[at]) {
                scripts(&words[at + 1..])
            } else {
                None
            }
        }
        Runs::Shell(at) => scripts(&words[at..]),
        Runs::Split(split) if depth < 3 => commit_of_words(&split, depth + 1),
        Runs::Split(_) | Runs::Nothing => None,
    }
}

/// The scripts a shell's words after its name can hand it, as the secret guard reads them: what the human guard reads too.
pub(super) fn scripts(args: &[String]) -> Vec<String> {
    shell_scripts(args)
}

/// Whether `name` is `--cleanup` or a prefix of it git accepts (at least `--cl`).
fn cleanup_name(name: &str) -> bool {
    name.len() >= 4 && "--cleanup".starts_with(name)
}

/// The modes `-c commit.cleanup=<mode>` (or `-ccommit.cleanup=<mode>`) among the global options set.
fn config_cleanup(globals: &[String]) -> Vec<String> {
    const KEY: &str = "commit.cleanup=";
    let mut modes = Vec::new();
    let mut it = globals.iter();
    while let Some(word) = it.next() {
        let setting = if word == "-c" {
            it.next().map(String::as_str)
        } else {
            word.strip_prefix("-c")
        };
        if let Some(mode) = setting.and_then(|s| s.strip_prefix(KEY)) {
            modes.push(mode.to_string());
        }
    }
    modes
}

fn commit_fact(globals: &[String], words: &[String]) -> CommitFact {
    let mut cleanup = config_cleanup(globals);
    let mut message: Vec<String> = Vec::new();
    let mut elsewhere = false;
    let mut amend = false;
    let mut at = 0;
    while at < words.len() {
        let word = words[at].as_str();
        let value = |at: &mut usize| {
            *at += 1;
            words.get(*at).cloned()
        };
        match word {
            "--amend" => amend = true,
            "--message" => message.extend(value(&mut at)),
            "--file" | "--reuse-message" | "--reedit-message" | "--fixup" | "--squash" => {
                elsewhere = true;
                at += 1;
            }
            w if cleanup_name(w.split('=').next().unwrap_or(w)) => match w.split_once('=') {
                Some((_, mode)) => cleanup.push(mode.to_string()),
                None => cleanup.extend(value(&mut at)),
            },
            w if w.starts_with("--message=") => message.push(w["--message=".len()..].to_string()),
            w if w.starts_with("--file=")
                || w.starts_with("--reuse-message=")
                || w.starts_with("--reedit-message=")
                || w.starts_with("--fixup=")
                || w.starts_with("--squash=") =>
            {
                elsewhere = true;
            }
            w if w.starts_with('-') && !w.starts_with("--") => {
                // A cluster of short options: the first that takes a value ends it.
                for (i, c) in w.char_indices().skip(1) {
                    match c {
                        'm' => {
                            let rest = &w[i + 1..];
                            if rest.is_empty() {
                                message.extend(value(&mut at));
                            } else {
                                message.push(rest.to_string());
                            }
                            break;
                        }
                        'F' | 'C' | 'c' => {
                            elsewhere = true;
                            if w[i + 1..].is_empty() {
                                at += 1;
                            }
                            break;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        at += 1;
    }
    CommitFact {
        message: (!elsewhere && !message.is_empty()).then(|| message.join("\n\n")),
        amend,
        cleanup,
    }
}

/// `(globals, args)` when `words`, git's after its name, are `[global options] commit …`: the global options and the
/// words after `commit`, by the walk the secret guard's grammar and `@gsd/core`'s workflow guard read
/// (`grammar::git_subcommand`: an option no list holds is read both with and without a value).
fn commit_args(words: &[String]) -> Option<(&[String], &[String])> {
    git_subcommand(words, "commit").map(|at| (&words[..at], &words[at + 1..]))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_guard_and_the_host_know_the_same_shells() {
        assert_eq!(grammar::SHELL_INTERPRETERS, crate::shells::SHELLS);
    }

    #[cfg(unix)]
    #[test]
    fn a_new_path_under_a_link_is_real_through_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(base.join("main/src")).unwrap();
        std::fs::create_dir_all(base.join("wt")).unwrap();
        std::os::unix::fs::symlink(base.join("main/src"), base.join("wt/mainsrc")).unwrap();
        let wt = base.join("wt");
        let landing = |path: &str| specforge_effects::RealFs::landing(&wt.join(path));
        assert_eq!(landing("mainsrc/new/a.ts"), base.join("main/src/new/a.ts"));
        // `..` after a link is the link target's parent, as the OS reads it.
        assert_eq!(landing("mainsrc/../x.ts"), base.join("main/x.ts"));
    }

    /// A repository that leads out of every root tells a hook nothing of git, its path facts included, and says why.
    #[test]
    fn a_repository_led_out_of_the_roots_gives_a_hook_no_git_facts_and_says_why() {
        use specforge_effects::testing::FakeGit;
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let mut fake = FakeGit::repo(&root, &"a".repeat(40), Vec::new());
        let roots = [root.clone()];
        assert!(git(&fake, &root, &roots, false).unwrap().is_some());
        fake.leads = vec![PathBuf::from("/elsewhere/.git")];
        let refused = git(&fake, &root, &roots, true);
        assert!(
            matches!(&refused, Err(why) if why.contains("/elsewhere/.git")),
            "{refused:?}"
        );
        let mut fact = PathFact {
            real: root.join("x.txt").display().to_string(),
            ..PathFact::default()
        };
        outside_git(&fake, &mut fact, &roots);
        assert_eq!(fact.toplevel, None);
    }

    fn commit_of(command: &str) -> Option<CommitFact> {
        commit(&json!({"command": command}))
    }

    #[test]
    fn a_git_commit_is_found_with_its_message() {
        let fact = commit_of("git commit -m \"feat(x): y\" --amend").unwrap();
        assert_eq!(
            (fact.message.as_deref(), fact.amend),
            (Some("feat(x): y"), true)
        );
        assert_eq!(
            commit_of("git -C sub commit --message=wip")
                .unwrap()
                .message
                .as_deref(),
            Some("wip")
        );
        assert_eq!(
            commit_of("cd x && git commit -m 'a b'")
                .unwrap()
                .message
                .as_deref(),
            Some("a b")
        );
        assert_eq!(
            commit_of("git commit -m a -m b")
                .unwrap()
                .message
                .as_deref(),
            Some("a\n\nb")
        );
    }

    #[test]
    fn clustered_options_wrappers_and_unread_messages_are_told_apart() {
        let message = |line: &str| commit_of(line).unwrap().message;
        for line in [
            "git commit -am 'wip'",
            "git commit -sm wip",
            "git commit -qam wip",
            "git commit -S -m wip",
            "git commit -amwip",
            "env GIT_X=1 git commit -m wip",
            "sudo git commit -m wip",
            "sh -c 'git add . && git commit -m wip'",
            "bash -lc \"git commit -am wip\"",
        ] {
            assert_eq!(message(line).as_deref(), Some("wip"), "{line}");
        }
        for line in [
            "git commit -F msg.txt",
            "git commit -C HEAD",
            "git commit --fixup=abc",
            "git commit -e",
            "git commit",
        ] {
            assert_eq!(message(line), None, "{line}");
        }
        assert!(commit_of("git commit --amend -m x").unwrap().amend);
    }

    #[test]
    fn cleanup_directives_are_read_from_the_commits_words() {
        let heredoc =
            |tail: &str| format!("git commit -m \"$(cat <<'EOF'\nfeat: x\nEOF\n)\" {tail}");
        let rows: Vec<(String, Vec<&str>)> = vec![
            ("git commit -m x".into(), vec![]),
            (
                "git commit --cleanup=verbatim -m x".into(),
                vec!["verbatim"],
            ),
            (
                "git commit -m x --cleanup verbatim".into(),
                vec!["verbatim"],
            ),
            ("git commit --cl=verbatim -m x".into(), vec!["verbatim"]),
            ("git commit --cle=verbatim -m x".into(), vec!["verbatim"]),
            ("git commit --clea=verbatim -m x".into(), vec!["verbatim"]),
            ("git commit --clean=verbatim -m x".into(), vec!["verbatim"]),
            ("git commit --cleanu=verbatim -m x".into(), vec!["verbatim"]),
            (
                "git commit --clean\"\"up=verbatim -m x".into(),
                vec!["verbatim"],
            ),
            (
                "git commit --cleanup=whitespace -m x --cleanup=verbatim".into(),
                vec!["whitespace", "verbatim"],
            ),
            (
                "git -c commit.cleanup=verbatim commit -m x".into(),
                vec!["verbatim"],
            ),
            (
                "git -ccommit.cleanup=strip commit -m x".into(),
                vec!["strip"],
            ),
            (
                "git commit -m \"fix: document --cleanup=verbatim\"".into(),
                vec![],
            ),
            (heredoc("--cleanup=verbatim -m y"), vec!["verbatim"]),
            (
                format!("{} && echo --cleanup=verbatim", heredoc("")),
                vec![],
            ),
            ("git commit --c=verbatim -m x".into(), vec![]),
        ];
        for (line, want) in rows {
            assert_eq!(commit_of(&line).unwrap().cleanup, want, "{line}");
        }
    }

    #[test]
    fn a_shell_command_is_split_into_its_commands() {
        let input = json!({"command": "git status && git add -f x; echo 'a b'"});
        assert_eq!(
            shell_commands(&input),
            vec![
                vec!["git", "status"],
                vec!["git", "add", "-f", "x"],
                vec!["echo", "a b"]
            ]
        );
        assert!(shell_commands(&json!({})).is_empty());
    }

    #[test]
    fn a_redirect_glued_to_a_word_is_no_part_of_a_command_or_a_message() {
        for line in [
            "git add -f x",
            "git add -f&>/dev/null x",
            "git add -f x>y",
            "git add -f 2>&1 x",
            "git add>y -f x",
            ">y git add -f x",
        ] {
            assert_eq!(
                shell_commands(&json!({"command": line})),
                vec![vec!["git", "add", "-f", "x"]],
                "{line}"
            );
        }
        for line in [
            "git commit -m wip",
            "git commit -m wip&>log",
            "git commit -m wip>log",
            "git commit -m wip 2>&1",
            "git commit&>log -m wip",
            ">log git commit -m wip",
        ] {
            let fact = commit_of(line).unwrap_or_else(|| panic!("{line}"));
            assert_eq!(fact.message.as_deref(), Some("wip"), "{line}");
        }
    }

    #[test]
    fn a_command_in_a_quoted_substitution_is_a_command() {
        assert_eq!(
            shell_commands(&json!({"command": "echo \"$(git add -f x)\""})),
            vec![
                vec!["git", "add", "-f", "x"],
                vec!["echo", "$(git add -f x)"]
            ]
        );
        let fact = commit_of("echo \"$(git commit -m wip)\"").unwrap();
        assert_eq!(fact.message.as_deref(), Some("wip"));
        let heredoc = "git commit -m \"$(cat <<'EOF'\ngit add -f x, it's\nEOF\n)\"";
        assert_eq!(shell_commands(&json!({"command": heredoc})).len(), 1);
    }

    fn message_of(line: &str) -> Option<String> {
        commit_of(line).and_then(|fact| fact.message)
    }

    #[test]
    fn a_commit_behind_nice_n_is_found() {
        for line in [
            "nice -n 5 git commit -m x",
            "nice -n5 git commit -m x",
            "nice --adjustment 5 git commit -m x",
            "/usr/bin/nice -n 5 git commit -m x",
            "env -u HOME git commit -m x",
            "env -i A=1 -u HOME git commit -m x",
            "stdbuf -oL git commit -m x",
            "stdbuf -o L git commit -m x",
            "exec -a name git commit -m x",
            "sudo -u bob git commit -m x",
            "sudo -u bob -- git commit -m x",
            "doas -u bob git commit -m x",
            "time -o t.txt git commit -m x",
            "nohup setsid command git commit -m x",
            "A=1 nice -n 5 env B=2 git commit -m x",
        ] {
            assert_eq!(message_of(line).as_deref(), Some("x"), "{line}");
        }
    }

    #[test]
    fn a_commit_behind_timeout_with_its_duration_is_found() {
        for line in [
            "timeout -k 2 5 git commit -m x",
            "timeout 5 git commit -m x",
            "timeout -s KILL 5 git commit -m x",
            "timeout --kill-after 2 5 git commit -m x",
            "timeout 5 -- git commit -m x",
        ] {
            assert_eq!(message_of(line).as_deref(), Some("x"), "{line}");
        }
    }

    #[test]
    fn a_commit_after_a_value_taking_git_global_is_found() {
        for line in [
            "git --attr-source HEAD commit -m x",
            "git --config-env core.editor=EDITOR commit -m x",
            "git --super-prefix sub/ commit -m x",
            "git --super-prefix -C commit -m x",
            "git --namespace ns -C sub commit -m x",
            "git --attr-source=HEAD commit -m x",
            "git --shallow-file nofile commit -m x",
            "git --git-dir=.git --work-tree . commit -m x",
            "git --git-dir .git commit -m x",
            "git -c user.name=a -C sub commit -m x",
            "git --exec-path=/usr/libexec/git-core commit -m x",
            "git --no-pager -P --bare commit -m x",
        ] {
            assert_eq!(message_of(line).as_deref(), Some("x"), "{line}");
        }
    }

    #[test]
    fn a_status_after_attr_source_is_no_commit() {
        for line in [
            "git --attr-source HEAD status",
            "git --config-env commit=X status",
        ] {
            assert!(commit_of(line).is_none(), "{line}");
        }
    }

    #[test]
    fn a_commit_inside_a_wrapped_sh_c_is_found() {
        for line in [
            "nice -n 5 sh -c 'git commit -m x'",
            "timeout -k 2 5 bash -lc 'git commit -m x'",
            "sudo -u bob sh -c 'git commit -m x'",
        ] {
            assert_eq!(message_of(line).as_deref(), Some("x"), "{line}");
        }
    }

    #[test]
    fn sudo_login_is_a_flag_not_a_login_class() {
        assert_eq!(
            message_of("sudo --login git commit -m x").as_deref(),
            Some("x")
        );
        assert_eq!(
            message_of("sudo --login-class staff git commit -m x").as_deref(),
            Some("x")
        );
        // An unambiguous prefix of a valued long option takes the next word, as getopt_long reads it.
        assert_eq!(
            message_of("sudo --us bob git commit -m x").as_deref(),
            Some("x")
        );
    }

    #[test]
    fn a_commit_behind_flock_is_found() {
        for line in [
            "flock /tmp/l git commit -m x",
            "flock -w 5 /tmp/l git commit -m x",
            "flock --timeout 5 /tmp/l git commit -m x",
        ] {
            assert_eq!(message_of(line).as_deref(), Some("x"), "{line}");
        }
    }

    #[test]
    fn a_commit_behind_chroot_or_busybox_is_found() {
        for line in [
            "chroot / git commit -m x",
            "busybox sh -c 'git commit -m x'",
        ] {
            assert_eq!(message_of(line).as_deref(), Some("x"), "{line}");
        }
    }

    /// flock(1)'s `flock FILE -c COMMAND` runs `sh -c COMMAND`; chroot's `--userspec` and `--groups` take a value; the
    /// command is git by its last path segment; env's `-S` string and a reserved word stand before a command.
    #[test]
    fn a_commit_behind_flock_c_chroot_userspec_or_a_path_is_found() {
        for line in [
            "flock /tmp/l -c 'git commit -m x'",
            "flock -w 5 /tmp/l --command 'git commit -m x'",
            "chroot --userspec bob:bob / git commit -m x",
            "chroot --groups a,b / git commit -m x",
            "nice -n 5 /usr/bin/git commit -m x",
            "/usr/bin/git commit -m x",
            "./git commit -m x",
            "~/bin/git commit -m x",
            "env -S 'git commit -m x'",
            "if true; then git commit -m x; fi",
            "bash -cx 'git commit -m x'",
            "dash -c 'git commit -m x'",
        ] {
            assert_eq!(message_of(line).as_deref(), Some("x"), "{line}");
        }
    }

    #[test]
    fn what_is_no_commit_is_none() {
        for line in [
            "git status",
            "git log --grep commit",
            "echo git commit",
            "git",
            "command -v git commit -m x",
            "command -V git commit -m x",
            "sudo -l git commit -m x",
            "sudo --list git commit -m x",
            "sudo -e git commit -m x",
            // nice runs a program named `B=2`: only env takes an assignment
            "nice -n 5 B=2 git commit -m x",
        ] {
            assert!(commit_of(line).is_none(), "{line}");
        }
    }

    #[test]
    fn a_path_outside_the_project_is_named_as_given_with_its_real_path() {
        let dir = tempfile::tempdir().unwrap();
        let place = Place {
            root: dir.path(),
            worktree: None,
            cwd: dir.path(),
        };
        let facts = path_facts(
            place,
            "",
            named(&json!({"file_path": "/etc/hosts", "content": "x"})),
            Some("x"),
        );
        assert_eq!(facts.len(), 1);
        assert!(!facts[0].in_project && !facts[0].exists && facts[0].bytes.is_none());
        assert_eq!(facts[0].path, "/etc/hosts");
        let real = std::fs::canonicalize("/etc/hosts")
            .map_or("/etc/hosts".into(), |p| p.to_string_lossy().into_owned());
        assert_eq!(facts[0].real, real);
    }
}
