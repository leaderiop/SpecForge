//! `specforge git commit` (ADR 0339 D5): stage what the user names, run the repository's own `pre-commit`,
//! `prepare-commit-msg`, `commit-msg` and `post-commit` hooks through the Process port, and record the index as a
//! commit by the identity git's configuration names. The git program is never run.

use std::path::{Path, PathBuf};

use serde::Serialize;
use specforge_common::remedy::printable;
use specforge_effects::git::{GitError, GitPlace, Recording, Removal, Sha, Staging};
use specforge_effects::process::{OUTPUT_CAP, USER_CEILING};
use specforge_effects::{
    Ceiling, EffectRequest, EnvVar, Output, ProcessClass, ProcessRequest, RealFs, Shown,
};

use super::super::{Access, Verbs, slashed};
use crate::{OpError, OpErrorKind};

/// What `git commit` is asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitRequest {
    pub message: String,
    /// The commit whose message and author this one reuses (`-C`), in place of `message`.
    pub reuse_message: Option<String>,
    /// Commit only the files at or under these paths, read from the current directory, as the worktree has them;
    /// what else is staged stays staged (`git commit -- <paths>`).
    pub only: Vec<PathBuf>,
    /// Staged first, read from the current directory: the files at or under each, as the worktree has them.
    pub add: Vec<PathBuf>,
    /// Out of the index first (`git rm --cached`), the files left on disk.
    pub remove: Vec<PathBuf>,
    /// Every tracked file staged first as the worktree has it (`git commit -a`).
    pub all: bool,
    /// Stage an ignored path `add` names too (`git add --force`).
    pub force: bool,
    pub allow_empty: bool,
    /// Run no hook (`--no-verify`).
    pub no_verify: bool,
}

/// `git commit`'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitAnswer {
    pub sha: String,
    /// The branch it moved; none when `HEAD` was detached.
    pub branch: Option<String>,
    pub parents: Vec<String>,
    /// The paths it changed against its first parent, from the repository's top.
    pub files: Vec<String>,
}

/// A write the port refused or failed, its words from the repository made printable.
pub(super) fn write_failed(error: GitError) -> OpError {
    OpError::new(
        OpErrorKind::PreconditionFailed,
        super::GIT_REFUSED,
        printable(&error.0).to_string(),
    )
}

pub fn commit(verbs: &Verbs, request: &CommitRequest) -> Result<CommitAnswer, OpError> {
    let place = verbs.place_to_write("commit")?;
    refuse_signing(verbs, &place, Signed::Commit)?;
    let git = &verbs.ports().git;
    // as git: before anything is staged or any hook runs. Dropped by any refusal below, the index is as it was.
    let mut held = git.hold_index(&place).map_err(write_failed)?;
    let reused = request
        .reuse_message
        .as_deref()
        .map(|revision| super::commit_named(verbs, &place, revision))
        .transpose()?;
    let typed = match &reused {
        Some(sha) => git.message(&place, sha).map_err(write_failed)?,
        None => request.message.clone(),
    };
    let message = cleaned(&typed).ok_or_else(empty_message)?;
    let only = held_from_top(verbs, &place, &request.only)?;
    let mut add = held_from_top(verbs, &place, &request.add)?;
    add.extend(only.iter().cloned());
    let staging = Staging {
        add,
        remove: held_from_top(verbs, &place, &request.remove)?,
        all: request.all,
        force: request.force,
        except: Vec::new(),
    };
    let stages = staging != Staging::default();
    if stages {
        held.stage(&staging).map_err(write_failed)?;
    }
    held.settled().map_err(write_failed)?;
    let hooks = Hooks::of(verbs, &place)?;
    let verify = !request.no_verify;
    let message = match hooks.before(verify) {
        false => message,
        // as git: what this commit staged is the lock's until it is recorded, and its hooks stage into that; a commit of
        // the index as it stands lets it go while they run, so that one can stage a file with git
        true if stages => handed(&hooks, held.file(), verify, &message, reused.as_ref())?,
        true => {
            drop(held);
            let index = place.index_file();
            let message = handed(&hooks, &index, verify, &message, reused.as_ref())?;
            held = git.hold_index(&place).map_err(write_failed)?;
            message
        }
    };
    let committed = held
        .commit(
            &message,
            &Recording {
                allow_empty: request.allow_empty,
                only,
                author_of: reused,
            },
        )
        .map_err(write_failed)?;
    if verify {
        // as git: the commit is made, whatever post-commit answers
        let _ = hooks.run("post-commit", &place.index_file(), &[]);
    }
    Ok(CommitAnswer {
        sha: committed.sha.as_str().to_string(),
        branch: committed.branch,
        parents: committed
            .parents
            .iter()
            .map(|p| p.as_str().to_string())
            .collect(),
        files: committed.files,
    })
}

/// `message` as the hooks that run before a commit leave it, `index` the index they read and stage into. As git:
/// `prepare-commit-msg` is handed it as a `message` (`-m`) even without `verify`, and `commit-msg` then; what they leave
/// is cleaned again. The file they are handed is this commit's alone, so no other commit's message is read back.
fn handed(
    hooks: &Hooks<'_>,
    index: &Path,
    verify: bool,
    message: &str,
    reused: Option<&Sha>,
) -> Result<String, OpError> {
    if verify {
        hooks.run("pre-commit", index, &[])?;
    }
    let git = &hooks.verbs.ports().git;
    let handed = git
        .hand_message(hooks.place, message)
        .map_err(write_failed)?;
    let file = handed.file().to_string_lossy().into_owned();
    // as git hands the hook its source: `commit` and the commit for -C, else `message`
    let source = match reused {
        Some(sha) => vec![file.clone(), "commit".to_string(), sha.as_str().to_string()],
        None => vec![file.clone(), "message".to_string()],
    };
    hooks.run("prepare-commit-msg", index, &source)?;
    if verify {
        hooks.run("commit-msg", index, &[file])?;
    }
    let edited = handed.read().map_err(write_failed)?;
    cleaned(&edited).ok_or_else(empty_message)
}

/// What `git add` is asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddRequest {
    /// Read from the current directory: the files at or under each, as the worktree has them.
    pub paths: Vec<PathBuf>,
    /// Every file under the top, untracked ones too, when no path is named (`git add -A`).
    pub all: bool,
    /// Left out, whatever else names them (`git add -- ':!path'`).
    pub except: Vec<PathBuf>,
    /// Leave out the project's spec files, wherever this is typed.
    pub except_spec: bool,
    /// Stage an ignored path too (`git add --force`).
    pub force: bool,
}

/// `git add`: stage the files named as the worktree has them, a deleted one leaving the index, and answer the
/// status after.
pub fn add(verbs: &Verbs, request: &AddRequest) -> Result<super::StatusAnswer, OpError> {
    let place = verbs.place_to_write("add")?;
    let mut add = held_from_top(verbs, &place, &request.paths)?;
    if add.is_empty() && request.all {
        add.push("*".to_string());
    }
    let mut except = held_from_top(verbs, &place, &request.except)?;
    if request.except_spec {
        let specs = super::spec_paths(verbs, &place);
        let changed = verbs
            .ports()
            .git
            .status_by_file(&place)
            .map_err(super::failed)?;
        except.extend(
            changed
                .entries
                .into_iter()
                .flat_map(|entry| [Some(entry.path), entry.orig_path])
                .flatten()
                .filter(|path| specs.holds(path)),
        );
    }
    let staging = Staging {
        add,
        force: request.force,
        except,
        ..Staging::default()
    };
    verbs
        .ports()
        .git
        .stage(&place, &staging)
        .map_err(write_failed)?;
    super::status(verbs, &[], false)
}

/// `git rm`'s answer: the paths taken out of the index, from the repository's top.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RmAnswer {
    pub removed: Vec<String>,
}

/// `git rm`: the index entries at `paths` (read from the current directory) out of the index, and unless
/// `removal.cached` their files off the disk.
pub fn rm(verbs: &Verbs, paths: &[PathBuf], removal: Removal) -> Result<RmAnswer, OpError> {
    let place = verbs.place_to_write("rm")?;
    let mut specs = pathspecs(verbs, &place, paths)?;
    // the top is a directory, which git removes only with -r: as `*` it would be a glob that names every file
    for (spec, typed) in specs.iter_mut().zip(paths) {
        if spec == "*" && held(verbs, typed)? == place.toplevel {
            *spec = ".".into();
        }
    }
    let paths = specs;
    let removed = verbs
        .ports()
        .git
        .remove(&place, &paths, removal)
        .map_err(write_failed)?;
    Ok(RmAnswer { removed })
}

/// `git hook run`'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookAnswer {
    /// The hook was there and ran (and passed); false only under `ignore_missing`.
    pub ran: bool,
}

/// `git hook run <name> -- <args>`: the repository's hook `name`, found and run as a commit runs its hooks. A hook
/// that is not there is refused unless `ignore_missing`; a name is a hook's file name, never a path.
pub fn hook_run(
    verbs: &Verbs,
    name: &str,
    args: &[String],
    ignore_missing: bool,
) -> Result<HookAnswer, OpError> {
    let named = !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !named {
        return Err(OpError::new(
            OpErrorKind::InvalidInput,
            OpErrorKind::InvalidInput.as_str(),
            format!(
                "{} names no hook: a hook's name is its file's, such as pre-commit",
                printable(name)
            ),
        ));
    }
    let place = verbs.place_to_write("hook run")?;
    let ran = Hooks::of(verbs, &place)?.run_for(name, &place.index_file(), args, false)?;
    if !ran && !ignore_missing {
        return Err(OpError::new(
            OpErrorKind::PreconditionFailed,
            super::HOOK_CANNOT_RUN,
            format!("the repository has no {name} hook git would run"),
        )
        .with_suggestion("specforge git hook run --ignore-missing answers ran: false instead"));
    }
    Ok(HookAnswer { ran })
}

/// What git signs when the repository asks: every commit, or every annotated tag.
#[derive(Debug, Clone, Copy)]
pub(super) enum Signed {
    Commit,
    Tag,
}

/// specforge signs nothing: a repository that asks for `what` to be signed gets none rather than an unsigned one.
pub(super) fn refuse_signing(verbs: &Verbs, place: &GitPlace, what: Signed) -> Result<(), OpError> {
    let key = match what {
        Signed::Commit => "commit.gpgSign",
        Signed::Tag => "tag.gpgSign",
    };
    let signs = verbs
        .ports()
        .git
        .config_flag(place, key)
        .map_err(write_failed)?;
    if signs == Some(true) {
        let (kind, last) = match what {
            Signed::Commit => ("commit", "commit"),
            Signed::Tag => ("annotated tag", "tag"),
        };
        return Err(OpError::new(
            OpErrorKind::PreconditionFailed,
            super::SIGNING_UNSUPPORTED,
            format!(
                "the repository asks every {kind} to be signed ({key}), and specforge signs none"
            ),
        )
        .with_suggestion(format!(
            "sign it with the git program, or set {key} to false for this {last}'s repository"
        )));
    }
    Ok(())
}

fn empty_message() -> OpError {
    OpError::new(
        OpErrorKind::InvalidInput,
        OpErrorKind::InvalidInput.as_str(),
        "the commit message is empty",
    )
}

/// `message` as git keeps a message given with `-m` (its `whitespace` cleanup): each line's trailing whitespace
/// dropped, blank lines at either end dropped and runs of them made one, a newline at the end. Every other byte, a
/// trailer's included, is kept. `None` when nothing is left.
pub fn cleaned(message: &str) -> Option<String> {
    let mut out = String::new();
    let mut blank = false;
    for line in message.lines().map(str::trim_end) {
        if line.is_empty() {
            blank = !out.is_empty();
            continue;
        }
        if blank {
            out.push('\n');
            blank = false;
        }
        out.push_str(line);
        out.push('\n');
    }
    (!out.is_empty()).then_some(out)
}

/// Each typed path (read from the current directory) as a path from the repository's top: one the project's roots do
/// not hold for a write (outside them, or the host's own state), or one outside the working tree, is refused.
pub(super) fn held_from_top(
    verbs: &Verbs,
    place: &GitPlace,
    typed: &[PathBuf],
) -> Result<Vec<String>, OpError> {
    typed
        .iter()
        .map(|path| {
            let at = held(verbs, path)?;
            let rel = from_top(place, &at, path)?;
            // the top itself: every path under it
            Ok(if rel.is_empty() { "*".to_string() } else { rel })
        })
        .collect()
}

/// [`held_from_top`], except that a pathspec with magic (`:(glob)**/*.spec`) is passed on for the adapter to match,
/// as `git rm` and `git restore` take one. It is read from the repository's top, so it is refused unless the current
/// directory is that top, held to the roots for a write.
pub(super) fn pathspecs(
    verbs: &Verbs,
    place: &GitPlace,
    typed: &[PathBuf],
) -> Result<Vec<String>, OpError> {
    let magic = |path: &PathBuf| path.to_string_lossy().starts_with(':');
    if !typed.iter().any(magic) {
        return held_from_top(verbs, place, typed);
    }
    if held(verbs, Path::new("."))? != place.toplevel {
        return Err(OpError::new(
            OpErrorKind::InvalidInput,
            OpErrorKind::InvalidInput.as_str(),
            format!(
                "a pathspec with magic is read from the repository's top, {}, not from this directory",
                printable(&place.toplevel.to_string_lossy())
            ),
        )
        .with_suggestion("run it from the repository's top, or name the top with specforge git <verb> --in"));
    }
    typed
        .iter()
        .map(|path| match magic(path) {
            true => Ok(path.to_string_lossy().into_owned()),
            false => {
                held_from_top(verbs, place, std::slice::from_ref(path)).map(|mut one| one.remove(0))
            }
        })
        .collect()
}

/// `path` (read from the current directory, a link at its name not followed) from the repository's top, with no root
/// asked to hold it: what only filters reads nothing there. Empty for the top itself.
pub(super) fn named_from_top(
    verbs: &Verbs,
    place: &GitPlace,
    path: &Path,
) -> Result<String, OpError> {
    let written = verbs.cwd().join(path);
    let at = match (written.file_name(), written.parent()) {
        (Some(name), Some(parent)) => RealFs::landing(parent).join(name),
        _ => RealFs::landing(&written),
    };
    from_top(place, &at, path)
}

/// `at`, where the path `typed` landed, from the repository's top.
fn from_top(place: &GitPlace, at: &Path, typed: &Path) -> Result<String, OpError> {
    let rel = at.strip_prefix(&place.toplevel).map_err(|_| {
        OpError::new(
            OpErrorKind::InvalidInput,
            super::OUTSIDE_REPOSITORY,
            format!(
                "{} is outside the repository at {}",
                printable(&typed.to_string_lossy()),
                printable(&place.toplevel.to_string_lossy())
            ),
        )
    })?;
    Ok(slashed(rel))
}

/// Where `path` (read from the current directory) lands, once the project's roots hold it for a write and it is not
/// the host's own state or a credential file. shortcut: the name itself is checked, not each file under a directory
/// (`.specforge/` is git-ignored by `specforge init`); upgrade if a directory-wide write must skip them.
pub(super) fn held(verbs: &Verbs, path: &Path) -> Result<PathBuf, OpError> {
    let located = verbs.located(path, &Access::Write)?;
    refuse_withheld(&located.rel, &path.to_string_lossy(), "written")?;
    Ok(located.at)
}

/// Refuses a repository path that is the host's own state or a credential file: it is never `done` through git.
pub(super) fn refuse_withheld(rel: &str, typed: &str, done: &str) -> Result<(), OpError> {
    if !specforge_effects::contained::withheld(rel) {
        return Ok(());
    }
    Err(OpError::new(
        OpErrorKind::PermissionDenied,
        OpErrorKind::PermissionDenied.as_str(),
        format!(
            "{} is withheld: the host's own state and credential files are never {done} through git",
            printable(typed)
        ),
    ))
}

/// The repository's hooks, where git finds them.
pub(super) struct Hooks<'v> {
    verbs: &'v Verbs,
    place: &'v GitPlace,
    dir: PathBuf,
}

impl<'v> Hooks<'v> {
    /// `core.hooksPath` as git interpolates it (`~/`, `~user/`), from the top when relative, else the common
    /// directory's `hooks`.
    pub(super) fn of(verbs: &'v Verbs, place: &'v GitPlace) -> Result<Self, OpError> {
        let configured = verbs
            .ports()
            .git
            .config_path(place, "core.hooksPath")
            .map_err(write_failed)?;
        let dir = match configured {
            Some(path) => place.toplevel.join(path),
            None => place.common_dir.join("hooks"),
        };
        Ok(Hooks { verbs, place, dir })
    }

    /// The hook `name`, when git would run it: a file, executable on Unix (git passes over one that is not).
    fn find(&self, name: &str) -> Option<PathBuf> {
        let hook = self.dir.join(name);
        let meta = std::fs::metadata(&hook).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then_some(hook)
        }
        #[cfg(not(unix))]
        meta.is_file().then_some(hook)
    }

    /// Whether a hook runs before a commit is recorded, `verify` or not.
    fn before(&self, verify: bool) -> bool {
        let skipped = |name: &str| !verify && name != "prepare-commit-msg";
        ["pre-commit", "prepare-commit-msg", "commit-msg"]
            .into_iter()
            .any(|name| !skipped(name) && self.find(name).is_some())
    }

    /// Run the hook `name` with `args` in the working tree's top over the index at `index`, when it is there: its output
    /// goes to stderr, so stdout keeps the answer. A hook that fails refuses; one that cannot run refuses too (fail
    /// closed) and names `--no-verify`.
    pub(super) fn run(&self, name: &str, index: &Path, args: &[String]) -> Result<(), OpError> {
        self.run_for(name, index, args, true).map(|_| ())
    }

    /// [`Hooks::run`], and whether the hook was there to run; a failure names the commit it stops only when
    /// `committing`.
    fn run_for(
        &self,
        name: &str,
        index: &Path,
        args: &[String],
        committing: bool,
    ) -> Result<bool, OpError> {
        let Some(hook) = self.find(name) else {
            return Ok(false);
        };
        let advice = |error: OpError| match committing {
            true => error.with_suggestion(no_verify(name)),
            false => error,
        };
        let program = slashed(&hook);
        // Windows runs a hook script through the `sh` the runner finds, as Git for Windows does.
        let mut argv = if cfg!(windows) {
            vec!["sh".to_string(), program]
        } else {
            vec![program]
        };
        argv.extend(args.iter().cloned());
        let request = ProcessRequest {
            argv,
            env: vec![EnvVar {
                name: "GIT_INDEX_FILE".to_string(),
                value: Some(index.to_string_lossy().into_owned()),
            }],
            stdin: Some(Vec::new()),
            deadline_ms: u64::try_from(USER_CEILING.as_millis()).unwrap_or(u64::MAX),
            output_cap: OUTPUT_CAP,
            ..ProcessRequest::default()
        };
        let shown = printable(&hook.to_string_lossy()).to_string();
        self.verbs
            .permit(&EffectRequest::Process(request.clone()))
            .map_err(advice)?;
        let outcome = self.verbs.ports().process.run_within(
            &request,
            &self.place.toplevel,
            Output::Tee {
                capture: &mut std::io::sink(),
                shown: Shown::Stderr,
            },
            Ceiling::User,
        );
        let stopped = if committing {
            ": nothing was committed"
        } else {
            ""
        };
        match outcome.class {
            ProcessClass::Exited(0) => Ok(true),
            ProcessClass::NotFound | ProcessClass::CannotStart(_) | ProcessClass::NoDirectory => {
                Err(advice(OpError::new(
                    OpErrorKind::PreconditionFailed,
                    super::HOOK_CANNOT_RUN,
                    format!("the {name} hook {shown} {}", outcome.class),
                )))
            }
            class => Err(advice(OpError::new(
                OpErrorKind::PreconditionFailed,
                super::HOOK_REFUSED,
                format!("the {name} hook {shown} {class}{stopped}"),
            ))),
        }
    }
}

fn no_verify(name: &str) -> String {
    if name == "prepare-commit-msg" {
        return format!(
            "fix what the {name} hook reports: git runs it even when no hook is to run, and so does specforge"
        );
    }
    format!(
        "fix what the {name} hook reports, or run specforge git commit --no-verify to commit without the repository's hooks"
    )
}

#[cfg(test)]
mod tests {
    use super::cleaned;

    #[test]
    fn a_message_is_cleaned_as_git_cleans_one_given_with_m() {
        assert_eq!(
            cleaned("  \n\nsubject  \n\n\n\nbody\t\n\nGsd-Task: 7\n\n").as_deref(),
            Some("subject\n\nbody\n\nGsd-Task: 7\n")
        );
        assert_eq!(cleaned("one line").as_deref(), Some("one line\n"));
        assert_eq!(cleaned(" \n\t\n"), None);
    }
}
