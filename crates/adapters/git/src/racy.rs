//! git's racy-clean rule kept across every index write, staging's and the ones libgit2 makes on its own (a checkout,
//! a reset, a merge): libgit2 judges an entry racy in nanoseconds, but git and gix compare a file's stat with its
//! entry's to the second, so an entry libgit2 leaves unsmudged can read clean after a same-size rewrite in the second
//! it was stamped.

use std::path::Path;

use specforge_effects::git::GitError;

use crate::comparing::differing;
use crate::failed;
use crate::files::{copied, inside, unmoved};

/// Whether nothing but the text of its file can tell if `entry` still stands for it: the entry is as new as its index,
/// written at the second `written`, and the file has the size and the second it was read with. As git: a file of
/// another size has changed, whatever its text.
pub(crate) fn racy(repo: &git2::Repository, entry: &git2::IndexEntry, written: i64) -> bool {
    i64::from(entry.mtime.seconds()) >= written
        && (repo.workdir().zip(inside(&entry.path).ok()))
            .and_then(|(top, path)| std::fs::symlink_metadata(top.join(path)).ok())
            .is_some_and(|meta| unmoved(entry, &meta))
}

/// `index` written with git's racy-clean rule kept: a [`racy`] entry whose file now differs is smudged (size 0) first,
/// so every reader compares that file's content. libgit2 judges this in nanoseconds, but git and gix compare a stat to
/// the second: a file rewritten to the same size in the second it was staged would read as unchanged once the index is
/// rewritten a second later.
pub(crate) fn write_index(
    repo: &git2::Repository,
    index: &mut git2::Index,
) -> Result<(), GitError> {
    // the index on disk is still the one read: its time is the second its entries were judged against
    if let Some(stamp) = index.path().and_then(Stamp::of) {
        smudge_racy(repo, index, stamp.second)?;
    }
    index.write().map_err(|e| failed("write the index", &e))
}

/// When an index was last written: the second git and gix judge its entries against, and the full time.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stamp {
    pub(crate) second: i64,
    pub(crate) time: std::time::SystemTime,
}

impl Stamp {
    pub(crate) fn of(index: &Path) -> Option<Stamp> {
        let time = std::fs::metadata(index).ok()?.modified().ok()?;
        let since = time.duration_since(std::time::UNIX_EPOCH).ok()?;
        let second = i64::try_from(since.as_secs()).ok()?;
        Some(Stamp { second, time })
    }
}

/// Keep in the index `repo` holds the racy-clean rule that libgit2 dropped when it wrote it itself (a checkout, a reset,
/// a merge, a stash), as [`write_index`] keeps it: libgit2 judged the entries against the index it replaced, last
/// written at `before`, in nanoseconds, so one racy to that index's second whose file now differs is smudged and the
/// index written again by `write`. The operation has landed by then, so a fix-up that fails is answered as what says
/// so, never as the operation's failure.
pub(crate) fn kept(
    repo: &git2::Repository,
    before: &Stamp,
    write: impl FnOnce(&mut git2::Index) -> Result<(), git2::Error>,
) -> Option<String> {
    let at = |e: git2::Error| failed("write the index", &e);
    let fixed = || {
        let mut index = repo.index().map_err(at)?;
        index.read(true).map_err(at)?;
        match smudge_racy(repo, &mut index, before.second)? {
            true => write(&mut index).map_err(at),
            false => Ok(()),
        }
    };
    let why: GitError = fixed().err()?;
    Some(format!(
        "the operation completed; only keeping git's racy-clean rule in the index failed ({}): a file rewritten in \
         this same second may read as unchanged until git refreshes the index (run git status)",
        why.0
    ))
}

/// Smudge (size 0) each entry of `index` that is [`racy`] at the second `written` and whose file differs from it, as git
/// does before it writes an index; `true` when one was.
fn smudge_racy(
    repo: &git2::Repository,
    index: &mut git2::Index,
    written: i64,
) -> Result<bool, GitError> {
    const STAGE_MASK: u16 = 0x3000;
    const GITLINK: u32 = 0o160000;
    let (racy, told): (Vec<git2::IndexEntry>, Vec<_>) = index
        .iter()
        .filter(|entry| {
            entry.flags & STAGE_MASK == 0
                && entry.mode != GITLINK
                && entry.file_size != 0
                && inside(&entry.path).is_ok()
                && i64::from(entry.mtime.seconds()) >= written
        })
        .partition(|entry| racy(repo, entry, written));
    // libgit2 would smudge these as it writes, and an edit of line ends alone would no longer be told. It passes over an
    // entry put in as a new one, not one put over another: so each goes out first
    for entry in told {
        (index.remove(gix::path::from_byte_slice(&entry.path), 0))
            .and_then(|()| index.add(&entry))
            .map_err(|e| failed("write the index", &e))?;
    }
    if racy.is_empty() {
        return Ok(false);
    }
    // as git: where one cannot be compared, a file being written now, each is taken for changed
    let changed = differing(
        repo,
        racy.iter().map(copied).collect(),
        Some(written),
        false,
    )
    .ok();
    let mut smudged = false;
    for mut entry in racy {
        if (changed.as_ref()).is_none_or(|changed| changed.contains_key(&entry.path)) {
            entry.file_size = 0;
            index
                .add(&entry)
                .map_err(|e| failed("write the index", &e))?;
            smudged = true;
        }
    }
    Ok(smudged)
}

#[cfg(test)]
mod tests;
