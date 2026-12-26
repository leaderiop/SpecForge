//! `specforge git commit` (ADR 0339 D5): stage what the user names, run the repository's own `pre-commit`,
//! `prepare-commit-msg`, `commit-msg` and `post-commit` hooks through the Process port, and record the index as a
//! commit by the identity git's configuration names. The git program is never run.

use std::path::{Path, PathBuf};

use serde::Serialize;
use specforge_common::remedy::printable;
use specforge_effects::RealFs;
use specforge_effects::git::{GitError, GitPlace, Recording, Removal, Staging};

use super::super::{Access, Verbs, slashed};
use super::hooks::{Commit, Hooks};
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
    if request.all && !only.is_empty() {
        return Err(OpError::new(
            OpErrorKind::InvalidInput,
            OpErrorKind::InvalidInput.as_str(),
            "specforge git commit --all takes every tracked file, and paths only those: ask for one of the two",
        ));
    }
    let staging = Staging {
        add: added(verbs, &place, &request.add)?,
        remove: held_from_top(verbs, &place, &request.remove)?,
        all: request.all,
        force: request.force,
        except: Vec::new(),
    };
    let stages = staging != Staging::default() || !only.is_empty();
    if stages {
        held.stage(&staging).map_err(write_failed)?;
    }
    match only.is_empty() {
        true => held.settled(),
        // as git: a conflict elsewhere stays in the index, for a later commit
        false => held.only(&only),
    }
    .map_err(write_failed)?;
    let recording = Recording {
        allow_empty: request.allow_empty,
        author_of: reused,
    };
    let hooks = Hooks::of(verbs, &place)?;
    let source = match &request.reuse_message {
        Some(revision) => vec!["commit", revision],
        None => vec!["message"],
    };
    let committed = Commit {
        hooks: &hooks,
        kept: stages,
        verify: !request.no_verify,
        source,
    }
    .record(held, &message, &recording)?;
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
    let mut add = added(verbs, &place, &request.paths)?;
    if add.is_empty() && request.all {
        add.push("*".to_string());
    }
    // left out in any case it is typed in: a miss would stage it
    let mut except = from_top_by(verbs, &place, &request.except, |at, _| at)?;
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

pub(super) fn empty_message() -> OpError {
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
    from_top_by(verbs, place, typed, |at, path| {
        as_typed(at, &verbs.cwd().join(path))
    })
}

/// [`held_from_top`] of what is to be staged. A folder typed as one keeps its slash: git then takes it in whatever the case of
/// its name.
fn added(verbs: &Verbs, place: &GitPlace, typed: &[PathBuf]) -> Result<Vec<String>, OpError> {
    let mut paths = held_from_top(verbs, place, typed)?;
    for (path, typed) in paths.iter_mut().zip(typed) {
        let last = typed.as_os_str().as_encoded_bytes().last();
        if last.is_some_and(|byte| std::path::is_separator(char::from(*byte))) && path != "*" {
            path.push('/');
        }
    }
    Ok(paths)
}

/// `at`, where `written` landed, with the names it ends with in the case they were typed in: a system that takes two
/// cases for one gives the disk's, and git reads a name as it was typed.
fn as_typed(mut at: PathBuf, written: &Path) -> PathBuf {
    let (mut typed, mut names) = (written.to_path_buf(), Vec::new());
    while let (Some(landed), Some(name)) = (at.file_name(), typed.file_name()) {
        let folded = |name: &std::ffi::OsStr| name.to_string_lossy().to_lowercase();
        if landed != name && (folded(landed) != folded(name) || typed.is_symlink()) {
            break;
        }
        names.push(name.to_os_string());
        at.pop();
        typed.pop();
    }
    at.extend(names.iter().rev());
    at
}

fn from_top_by(
    verbs: &Verbs,
    place: &GitPlace,
    typed: &[PathBuf],
    spelled: impl Fn(PathBuf, &Path) -> PathBuf,
) -> Result<Vec<String>, OpError> {
    typed
        .iter()
        .map(|path| {
            let at = spelled(held(verbs, path)?, path);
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
