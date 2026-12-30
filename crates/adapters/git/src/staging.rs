//! What `git add` and a commit's `-a` and paths put in the index. Not libgit2's `add_all`: it compares every file of the
//! worktree and maps each changed one into memory before it asks which are wanted, so a file somebody was saving
//! meanwhile, and nobody asked for, refused the staging or ended the process. Here the files asked for are the only ones
//! read, as in git. A path is a path, never a pattern: the `[1]` of `a[1].txt` is part of its name.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use specforge_common::remedy::{command, printable};
use specforge_effects::git::{GitError, GitPlace, Staging};

use crate::comparing::{absent, typed};
use crate::failed;
use crate::files::looking::{refuse_other, repository};
use crate::files::{
    Files, Paths, Way, announced, assumed, converted, head_commit, is_link, tree_of,
};
use crate::racy::write_index;
use crate::suggesting::{from_there, typed_again};
use crate::write::only_left_out;

/// Whether the file at `path` is `at`, or under it; `*` is every file's.
fn named(at: &str, path: &Path) -> bool {
    at == "*" || path.starts_with(at)
}

/// `staging` written into the index of `repo`, which is `place`'s.
pub(crate) fn stage(
    repo: &git2::Repository,
    place: &GitPlace,
    staging: &Staging,
) -> Result<(), GitError> {
    let staged = |e: git2::Error| failed("stage the files", &e);
    let staging = &Staging {
        add: typed(repo, &staging.add),
        remove: typed(repo, &staging.remove),
        except: typed(repo, &staging.except),
        ..staging.clone()
    };
    let worktree = Files::of(repo, place, "stage the files")?;
    let left_out = |path: &Path| {
        let path = gix::path::to_unix_separators_on_windows(gix::path::into_bstr(path));
        worktree.left_out(&path)
    };
    let mut index = repo.index().map_err(|e| failed("read the index", &e))?;
    let take = |index: &mut git2::Index, paths: &[String], untracked: bool| {
        // the index as it is by now
        let worktree = Files::of(repo, place, "stage the files")?;
        let asked = |path: &[u8]| {
            let path = gix::path::from_byte_slice(path);
            paths.iter().any(|at| named(at, path))
        };
        let mut found: BTreeMap<Vec<u8>, bool> = worktree.unstaged_of(&asked)?;
        for path in paths.iter().filter(|_| untracked) {
            let loose = match path.trim_end_matches('/') {
                "" | "*" => worktree.loose(staging.force, &found)?,
                name => {
                    let folder = name.len() < path.len();
                    worktree.typed(name.as_bytes(), folder, staging.force, &found)?
                }
            };
            found.extend(loose.into_iter().map(|path| (path, true)));
        }
        for (path, there) in found {
            let path = gix::path::from_byte_slice(&path).to_path_buf();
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
    let holds = |index: &git2::Index, at: &str| {
        let mut held = index.iter();
        held.any(|entry| named(at, gix::path::from_byte_slice(&entry.path)))
    };
    let mut unknown = staging.remove.clone();
    unknown.retain(|at| !holds(&index, at));
    if !unknown.is_empty() {
        // one whose deletion is staged by now is out already
        let head = tree_of(head_commit(repo)?.as_ref())?;
        unknown.retain(|at| !holds(&head, at));
    }
    if !staging.add.is_empty() {
        take(&mut index, &staging.add, true)?;
    }
    if let Some(at) = unknown.iter().find(|at| !holds(&index, at)) {
        return Err(GitError(format!(
            "{} did not match any files git tracks: nothing is taken out of the index",
            printable(at)
        )));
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
        take(&mut index, &["*".into()], false)?;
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
    refuse_other(&place.toplevel, path)?;
    staged_once(place, path)?;
    if let Some(why) = converted(repo, path, Way::In)? {
        return Err(GitError(format!("{why}: stage it with git")));
    }
    let new = || index.get_path(path, 0).is_none_or(|held| !is_link(&held));
    let own = repository(&place.toplevel.join(path)) && new();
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
            "{}",
            printable(&format!(
                "{} is a repository of its own: only the commit it is at is staged, not its files",
                path.display()
            ))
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
    let paths = &typed(repo, paths);
    let mut index = repo.index().map_err(|e| failed("read the index", &e))?;
    let head = tree_of(head_commit(repo)?.as_ref())?;
    let tracked: Paths = index.iter().chain(head.iter()).map(|e| e.path).collect();
    let at = |path: &[u8]| gix::path::from_byte_slice(path).to_path_buf();
    for path in paths {
        if !tracked.iter().any(|file| named(path, &at(file))) {
            let there = from_there(place, path);
            let add = command("specforge git add {}", &[&operand(&there)]);
            return Err(GitError(format!(
                "{path} did not match any files git tracks: stage a new one first ({})",
                typed_again(place, &add)
            )));
        }
    }
    let mut taken = tracked;
    taken.retain(|file| paths.iter().any(|path| named(path, &at(file))) && !worktree.flagged(file));
    let differs = worktree.unstaged_of(&|path| taken.contains(path))?;
    for (file, path) in taken.iter().map(|file| (file, at(file))) {
        let held = index.get_path(&path, 0);
        if !differs.contains_key(file) && held.is_some_and(|e| !assumed(&e) && !announced(&e)) {
            continue;
        }
        let file = place.toplevel.join(&path);
        if absent(&place.toplevel, &path) {
            index.remove_path(&path).map_err(staged)?;
        } else if file.is_dir() && !file.is_symlink() && !repository(&file) {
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

/// `Err` when the file at `path` in `place` has more than one name (ADR 0146): its content would leave in a commit.
/// A link stages its target's name and a directory (a submodule) nothing of its own, so neither is opened.
fn staged_once(place: &GitPlace, path: &Path) -> Result<(), GitError> {
    let file = place.toplevel.join(path);
    if !std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file()) {
        return Ok(());
    }
    let opened = specforge_common::regular::open_any(&file)
        .map_err(|e| failed(&format!("read {}", path.display()), &e))?;
    specforge_common::regular::refuse_if_linked(&opened).map_err(|why| {
        let path = path.to_string_lossy();
        let there = from_there(place, &path);
        let add = command(
            "specforge git add --all --except {}",
            &[&operand(&there)],
        );
        GitError(format!(
            "{path}: {why}, so nothing was staged: replace it with a plain copy (copy it to a new name, then move the \
             copy over it), or leave it out with {}, then run this again",
            typed_again(place, &add)
        ))
    })
}

/// `path` as a command takes it where no `--` stands before it: one that begins with a dash is no option.
fn operand(path: &str) -> Cow<'_, str> {
    match path.starts_with('-') {
        true => format!("./{path}").into(),
        false => path.into(),
    }
}
