//! What `git add` and a commit's `-a` and paths put in the index. Not libgit2's `add_all`: it compares every file of the
//! worktree and maps each changed one into memory before it asks which are wanted, so a file somebody was saving
//! meanwhile, and nobody asked for, refused the staging or ended the process. Here the files asked for are the only ones
//! read, as in git. A path is a path, never a pattern: the `[1]` of `a[1].txt` is part of its name.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use specforge_common::remedy::printable;
use specforge_effects::git::{GitError, GitPlace, Staging};

use crate::failed;
use crate::files::{Files, Paths, Way, announced, assumed, converted, head_commit, tree_of};
use crate::racy::write_index;
use crate::write::only_left_out;

/// Whether the file at `path` is `at`, or under it; `*` is every file's.
fn named(at: &str, path: &Path) -> bool {
    at == "*" || path.starts_with(at)
}

/// Which files of the worktree beside those the index tracks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Untracked {
    Out,
    In,
    /// The ignored ones too.
    Forced,
}

/// The files at or under `paths` that are not as the index has them, and whether each is on the disk.
fn changed(
    repo: &git2::Repository,
    index: &git2::Index,
    paths: &[String],
    untracked: Untracked,
) -> Result<Vec<(PathBuf, bool)>, git2::Error> {
    let mut options = git2::DiffOptions::new();
    options
        .update_index(false)
        .include_typechange(true)
        .disable_pathspec_match(true)
        .include_untracked(untracked != Untracked::Out)
        .recurse_untracked_dirs(untracked != Untracked::Out)
        .include_ignored(untracked == Untracked::Forced)
        .recurse_ignored_dirs(untracked == Untracked::Forced);
    if !paths.iter().any(|path| path == "*") {
        for path in paths {
            options.pathspec(path)?;
        }
    }
    let diff = repo.diff_index_to_workdir(Some(index), Some(&mut options))?;
    // A repository of its own in the worktree is one path, `sub/`; the index names it `sub`.
    let plain = |path: &Path| path.components().collect::<PathBuf>();
    Ok((diff.deltas())
        .filter_map(|delta| Some((plain(delta.old_file().path()?), delta.new_file().exists())))
        .collect())
}

/// The files `index` does not hold, as a stash takes them; a repository of its own is one path.
pub(crate) fn untracked(
    repo: &git2::Repository,
    index: &git2::Index,
) -> Result<Vec<PathBuf>, git2::Error> {
    let found = changed(repo, index, &["*".into()], Untracked::In)?;
    Ok(found.into_iter().map(|(path, _)| path).collect())
}

/// `staging` written into the index of `repo`, which is `place`'s.
pub(crate) fn stage(
    repo: &git2::Repository,
    place: &GitPlace,
    staging: &Staging,
) -> Result<(), GitError> {
    let staged = |e: git2::Error| failed("stage the files", &e);
    let worktree = Files::of(repo, place, "stage the files")?;
    let left_out = |path: &Path| {
        let path = gix::path::to_unix_separators_on_windows(gix::path::into_bstr(path));
        worktree.left_out(&path)
    };
    let mut index = repo.index().map_err(|e| failed("read the index", &e))?;
    for path in staging.add.iter().filter(|path| *path != "*") {
        added(place, repo, &index, path, staging.force, &left_out)?;
    }
    let take = |index: &mut git2::Index, paths: &[String], untracked| {
        for (path, there) in changed(repo, index, paths, untracked).map_err(staged)? {
            if staging.except.iter().any(|except| named(except, &path)) {
                continue;
            }
            // as git: a file left out is not deleted, and a new one there waits until it is taken in
            if left_out(&path) {
                match index.get_path(&path, 0) {
                    Some(_) => continue,
                    None => return Err(only_left_out(&path.display().to_string())),
                }
            }
            match there {
                true => as_it_is(repo, place, index, &path)?,
                false => index.remove_path(&path).map_err(staged)?,
            }
        }
        Ok(())
    };
    if !staging.add.is_empty() {
        let untracked = match staging.force {
            true => Untracked::Forced,
            false => Untracked::In,
        };
        take(&mut index, &staging.add, untracked)?;
    }
    if !staging.remove.is_empty() {
        let removed: Vec<PathBuf> = (index.iter())
            .map(|entry| gix::path::from_byte_slice(&entry.path).to_path_buf())
            .filter(|path| staging.remove.iter().any(|at| named(at, path)) && !left_out(path))
            .collect();
        for path in removed {
            index.remove_path(&path).map_err(staged)?;
        }
    }
    if staging.all {
        take(&mut index, &["*".into()], Untracked::Out)?;
    }
    write_index(repo, &mut index)
}

/// The file at `path` put in `index` as the worktree has it.
fn as_it_is(
    repo: &git2::Repository,
    place: &GitPlace,
    index: &mut git2::Index,
    path: &Path,
) -> Result<(), GitError> {
    staged_once(&place.toplevel, path)?;
    if let Some(why) = converted(repo, path, Way::In)? {
        return Err(GitError(format!("{why}: stage it with git")));
    }
    let own = place.toplevel.join(path).join(".git").exists() && index.get_path(path, 0).is_none();
    index.add_path(path).map_err(|e| match own {
        true => failed(
            &format!("stage {}, a repository of its own", path.display()),
            &e,
        ),
        false => failed("stage the files", &e),
    })?;
    // A repository of its own is staged as the commit it is at, and says so, as in git: a clone of this repository gets
    // no file of it.
    if own {
        eprintln!(
            "{} is a repository of its own: only the commit it is at is staged, not its files",
            printable(&path.display().to_string())
        );
    }
    Ok(())
}

/// `git commit -- <paths>`: each file at or under `paths` that `HEAD` or the index of `repo` holds put in that index as the
/// worktree has it, one that is gone taken out; and the index of the commit, `HEAD`'s files with those alone, written at
/// `own`. As git, `assume-unchanged` hides nothing from it, and a file left out of the worktree stays as `HEAD` has it.
pub(crate) fn only(
    repo: &git2::Repository,
    place: &GitPlace,
    paths: &[String],
    own: &Path,
) -> Result<(), GitError> {
    let staged = |e: git2::Error| failed("stage the files", &e);
    let worktree = Files::of(repo, place, "stage the files")?;
    let mut index = repo.index().map_err(|e| failed("read the index", &e))?;
    let head = tree_of(head_commit(repo)?.as_ref())?;
    let tracked: Paths = index.iter().chain(head.iter()).map(|e| e.path).collect();
    let at = |path: &[u8]| gix::path::from_byte_slice(path).to_path_buf();
    for path in paths {
        if !tracked.iter().any(|file| named(path, &at(file))) {
            return Err(GitError(format!(
                "{path} did not match any files git tracks: stage a new one first (specforge git add {path})"
            )));
        }
    }
    let mut taken = tracked;
    taken.retain(|file| {
        paths.iter().any(|path| named(path, &at(file)))
            && !(index.get_path(&at(file), 0).is_some() && worktree.left_out(file))
    });
    let differs: BTreeSet<PathBuf> = changed(repo, &index, paths, Untracked::Out)
        .map_err(staged)?
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    for path in taken.iter().map(|path| at(path)) {
        let held = index.get_path(&path, 0);
        if !differs.contains(&path) && held.is_some_and(|e| !assumed(&e) && !announced(&e)) {
            continue;
        }
        let file = place.toplevel.join(&path);
        let stands = !beyond(&place.toplevel, &path) && file.symlink_metadata().is_ok();
        if !stands {
            index.remove_path(&path).map_err(staged)?;
        } else if file.is_dir() && !file.is_symlink() && !file.join(".git").exists() {
            return Err(GitError(format!(
                "{} is a folder now: stage what is in it first, with specforge git add",
                path.display()
            )));
        } else {
            as_it_is(repo, place, &mut index, &path)?;
        }
    }
    write_index(repo, &mut index)?;
    let at_own = |e: git2::Error| failed("write the commit's index", &e);
    let mut alone = git2::Index::open(own).map_err(at_own)?;
    for entry in head.iter().filter(|entry| !taken.contains(&entry.path)) {
        // with what is known of its file, so that a hook that compares the two finds it as it is
        let known = index
            .get_path(&at(&entry.path), 0)
            .filter(|known| known.id == entry.id && known.mode == entry.mode && !announced(known));
        alone
            .add(known.as_ref().unwrap_or(&entry))
            .map_err(at_own)?;
    }
    for entry in taken.iter().filter_map(|path| index.get_path(&at(path), 0)) {
        alone.add(&entry).map_err(at_own)?;
    }
    alone.write().map_err(at_own)
}

/// Whether a folder on the way to `path` under `top` is a link: what is behind it is no file of this worktree.
fn beyond(top: &Path, path: &Path) -> bool {
    (path.ancestors().skip(1))
        .any(|folder| !folder.as_os_str().is_empty() && top.join(folder).is_symlink())
}

/// `Err` when the file at `path` under `top` has more than one name (ADR 0146): its content would leave in a commit.
/// A link stages its target's name and a directory (a submodule) nothing of its own, so neither is opened.
fn staged_once(top: &Path, path: &Path) -> Result<(), GitError> {
    let file = top.join(path);
    if !std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file()) {
        return Ok(());
    }
    let opened = specforge_common::regular::open_any(&file)
        .map_err(|e| failed(&format!("read {}", path.display()), &e))?;
    specforge_common::regular::refuse_if_linked(&opened).map_err(|why| {
        let path = path.display();
        GitError(format!(
            "{path}: {why}, so nothing was staged: replace it with a plain copy (copy it to a new name, then move the \
             copy over it), or leave it out with specforge git add --all --except {path}, then run this again"
        ))
    })
}

/// `git add`'s refusals of a path it is given (from the repository's top): one that matches no file on disk or in
/// the index, and an ignored one the index does not track, unless `force`.
fn added(
    place: &GitPlace,
    repo: &git2::Repository,
    index: &git2::Index,
    path: &str,
    force: bool,
    left_out: &dyn Fn(&Path) -> bool,
) -> Result<(), GitError> {
    let under = format!("{path}/");
    let mut tracked = (index.iter())
        .map(|entry| entry.path)
        .filter(|at| at == path.as_bytes() || at.starts_with(under.as_bytes()))
        .peekable();
    if tracked.peek().is_some() {
        return match tracked.any(|at| !left_out(gix::path::from_byte_slice(&at))) {
            true => Ok(()),
            false => Err(only_left_out(path)),
        };
    }
    if std::fs::symlink_metadata(place.toplevel.join(path)).is_err() {
        return Err(GitError(format!("{path} did not match any files")));
    }
    let ignored = repo
        .is_path_ignored(path)
        .map_err(|e| failed("read the ignore rules", &e))?;
    if ignored && !force {
        return Err(GitError(format!(
            "{path} is ignored by the repository's ignore rules: it is staged only when forced, as with specforge git commit --force"
        )));
    }
    Ok(())
}
