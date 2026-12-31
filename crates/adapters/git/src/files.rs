//! The one door to the files of a worktree (D-37(1)): what a switch, a merge, a pick, a reset, a restore, a stash and a
//! removal write, delete and leave is worked out here path by path, by git's own rules (`unpack-trees.c`), and before the
//! first change, so a refusal moves nothing. libgit2 is handed only names, each of a path where nothing stands any more:
//! given a tree, a pattern or "everything" to compare by itself, it deletes a repository inside the worktree with its
//! commits, a file taken out of the index, an edit under `skip-worktree`. A test refuses a call of its checkout, its
//! stash or its reset anywhere else in this crate.
//!
//! Left alone whatever a verb asks: a repository inside the worktree and a submodule (its folder, its `.git`, its files)
//! when an entry for it goes; a file the index does not hold; an entry under `skip-worktree`, the file and the flag; what
//! a sparse checkout leaves out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use specforge_common::remedy::printable;
use specforge_effects::git::{GitError, GitPlace};

use crate::comparing::{Disk, composes, folded};
use crate::failed;
use crate::racy::Stamp;

mod carrying;
mod cone;
mod fresh;
mod journal;
pub(crate) mod looking;
mod made;
mod pairs;
mod parting;
mod restoring;
mod stashing;
pub(crate) use carrying::{Way, converted};
use cone::Cone;
pub(crate) use fresh::{clone_into, worktree_at, worktree_gone};
pub(crate) use made::runs;
pub(crate) use parting::LINK as SYMLINK;
pub(crate) use stashing::{pop as stash_popped, push as stash_pushed, stashed};

/// The entries of an index or of a tree, by path, but those in conflict.
pub(crate) type Entries = BTreeMap<Vec<u8>, git2::IndexEntry>;
pub(crate) type Paths = BTreeSet<Vec<u8>>;

const LINK: u32 = 0o160000;
pub(crate) const SKIP: u16 = git2::IndexEntryExtendedFlag::SKIP_WORKTREE.bits();
const LATER: u16 = git2::IndexEntryExtendedFlag::INTENT_TO_ADD.bits();
pub(crate) const ASSUMED: u16 = git2::IndexEntryFlag::VALID.bits();
pub(crate) const STAGES: u16 = 0x3000;

/// Whether `entry` is a repository inside the worktree or a submodule: the commit it is at.
pub(crate) fn is_link(entry: &git2::IndexEntry) -> bool {
    entry.mode == LINK
}

/// Under `skip-worktree`: its file is the person's own, whatever it holds.
pub(crate) fn skipped(entry: &git2::IndexEntry) -> bool {
    entry.flags_extended & SKIP != 0
}

/// Under `assume-unchanged`: nobody asks whether its file changed.
pub(crate) fn assumed(entry: &git2::IndexEntry) -> bool {
    entry.flags & ASSUMED != 0
}

/// Announced with `git add -N` and not staged.
pub(crate) fn announced(entry: &git2::IndexEntry) -> bool {
    entry.flags_extended & LATER != 0
}

pub(crate) fn entries(index: &git2::Index) -> Entries {
    (index.iter())
        .filter(|entry| entry.flags & STAGES == 0)
        .map(|entry| (entry.path.clone(), entry))
        .collect()
}

/// The paths of `index` in conflict.
fn unmerged(index: &git2::Index) -> Paths {
    (index.iter())
        .filter(|entry| entry.flags & STAGES != 0)
        .map(|entry| entry.path)
        .collect()
}

/// Whether `path` names a file of attributes.
pub(crate) fn attributes(path: &[u8]) -> bool {
    path == b".gitattributes" || path.ends_with(b"/.gitattributes")
}

/// `commit`'s tree as an index of its own; empty for none, a branch without a commit.
pub(crate) fn tree_of(commit: Option<&git2::Commit<'_>>) -> Result<git2::Index, GitError> {
    let read = |e: git2::Error| failed("read a commit's files", &e);
    match commit {
        Some(commit) => tree_in(&commit.tree().map_err(read)?),
        None => git2::Index::new().map_err(read),
    }
}

/// `tree` as an index of its own. Refused where it holds a name git takes for no path of a worktree (`/abs`, `..`):
/// `git fsck` refuses such a tree.
pub(crate) fn tree_in(tree: &git2::Tree<'_>) -> Result<git2::Index, GitError> {
    let read = |e: git2::Error| failed("read a commit's files", &e);
    let mut index = git2::Index::new().map_err(read)?;
    index.read_tree(tree).map_err(read)?;
    index
        .iter()
        .try_for_each(|entry| inside(&entry.path).map(drop))?;
    Ok(index)
}

/// `index` without the names that are no path of a worktree: no file is one of them, and git2 panics on them.
fn named_well(index: &mut git2::Index) -> Result<(), GitError> {
    if index.iter().all(|entry| inside(&entry.path).is_ok()) {
        return Ok(());
    }
    let kept: Vec<git2::IndexEntry> = (index.iter())
        .filter(|entry| inside(&entry.path).is_ok())
        .collect();
    (index.clear())
        .and_then(|()| kept.iter().try_for_each(|entry| index.add(entry)))
        .map_err(|e| failed("read the index", &e))
}

/// `path` as one of the disk's, each of its parts a name and none of them git's own folder.
pub(crate) fn inside(path: &[u8]) -> Result<&Path, GitError> {
    let plain = |part: std::path::Component<'_>| matches!(part, std::path::Component::Normal(name) if !name.eq_ignore_ascii_case(".git"));
    (gix::path::try_from_byte_slice(path).ok())
        .filter(|rel| !path.is_empty() && rel.components().all(plain))
        .ok_or_else(|| {
            let path = String::from_utf8_lossy(path);
            GitError(format!(
                "{} is no path inside the worktree",
                printable(&path)
            ))
        })
}

/// `HEAD`'s commit; none on a branch without one.
pub(crate) fn head_commit(repo: &git2::Repository) -> Result<Option<git2::Commit<'_>>, GitError> {
    match repo.head().and_then(|head| head.peel_to_commit()) {
        Ok(commit) => Ok(Some(commit)),
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => Ok(None),
        Err(e) => Err(failed("read HEAD", &e)),
    }
}

/// The same file of the same mode.
fn same(a: &git2::IndexEntry, b: &git2::IndexEntry) -> bool {
    a.mode == b.mode && a.id == b.id && !announced(a) && !announced(b)
}

fn alike(a: Option<&git2::IndexEntry>, b: Option<&git2::IndexEntry>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => same(a, b),
        _ => false,
    }
}

/// `entry` again: git2's has no copy of its own.
pub(crate) fn copied(entry: &git2::IndexEntry) -> git2::IndexEntry {
    git2::IndexEntry {
        path: entry.path.clone(),
        ..*entry
    }
}

/// `entry` with nothing said of the file it stands for, which is not written yet.
fn unread(entry: &git2::IndexEntry, flags: u16, flags_extended: u16) -> git2::IndexEntry {
    let zero = git2::IndexTime::new(0, 0);
    git2::IndexEntry {
        ctime: zero,
        mtime: zero,
        dev: 0,
        ino: 0,
        mode: entry.mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: entry.id,
        flags,
        flags_extended,
        path: entry.path.clone(),
    }
}

/// Whether the file `meta` is of has the size and the second `entry` was read with.
pub(crate) fn unmoved(entry: &git2::IndexEntry, meta: &std::fs::Metadata) -> bool {
    let time = (meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|since| i32::try_from(since.as_secs()).ok());
    // an index keeps the low half of the size
    time == Some(entry.mtime.seconds()) && entry.file_size == meta.len() as u32
}

/// Whether the file `meta` is of is the one `entry` was read from, by what git compares without opening it.
pub(crate) fn read_as(entry: &git2::IndexEntry, meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    let same = {
        use std::os::unix::fs::MetadataExt as _;
        // an index keeps the low half of each
        entry.ino == meta.ino() as u32 && i64::from(entry.ctime.seconds()) == meta.ctime()
    };
    #[cfg(not(unix))]
    let same = true;
    same && unmoved(entry, meta)
}

/// `entry` with what `meta` says of its file, just written.
fn stamped(entry: &git2::IndexEntry, meta: &std::fs::Metadata) -> git2::IndexEntry {
    let mut out = copied(entry);
    let since = (meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .unwrap_or_default();
    // an index keeps the low half of each number
    out.mtime = git2::IndexTime::new(since.as_secs() as i32, since.subsec_nanos());
    out.file_size = meta.len() as u32;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        out.ctime = git2::IndexTime::new(meta.ctime() as i32, meta.ctime_nsec() as u32);
        (out.dev, out.ino) = (meta.dev() as u32, meta.ino() as u32);
        (out.uid, out.gid) = (meta.uid(), meta.gid());
    }
    out
}

/// The names a conflict gives its sides.
pub(crate) struct Labels {
    pub(crate) base: String,
    pub(crate) ours: String,
    pub(crate) theirs: String,
    /// The files of the other side, and those of the common ancestor.
    pub(crate) other: Entries,
    pub(crate) before: Entries,
}

/// What stands on the disk at a path, no link followed.
#[derive(Debug, PartialEq, Eq)]
enum Stands {
    Nothing,
    /// A file, or a link.
    File,
    Folder,
    /// What is no folder, at this path above it.
    Behind(PathBuf),
}

/// What a verb is about to do.
#[derive(Default)]
struct Plan {
    /// Put in the index.
    index: Entries,
    /// Out of the index.
    unindexed: Paths,
    /// Written on the disk.
    write: Entries,
    /// Off the disk.
    gone: Paths,
    /// Off the disk too, files no index holds: one that cannot go ends the verb.
    loose: Paths,
    /// Written on the disk and in the index as conflicts.
    conflicts: Paths,
    /// Those of them a side of which is a repository's commit: no file is written there.
    links: Paths,
    /// Those of them whose file is merged under the name a side gave it: nothing stands at the old one.
    renamed: Paths,
    /// The file each of those is now, by its name, and what stands beside one that has another's: an entry of the path whose
    /// attributes it is written by.
    edited: Entries,
    /// The stages of conflicts `edited` has the files of, which libgit2 is not to write.
    settled: BTreeSet<(Vec<u8>, i32)>,
    /// `git restore`'s: the attributes on the disk come before the index's, and the folders it empties go last.
    restoring: bool,
}

impl Plan {
    /// `path` in the index and on the disk as `entry`, its `skip-worktree` flag kept.
    fn put(&mut self, path: &[u8], entry: &git2::IndexEntry, skip: bool) {
        self.set(path, entry, skip);
        self.write.insert(path.to_vec(), copied(entry));
    }

    /// `path` in the index alone.
    fn set(&mut self, path: &[u8], entry: &git2::IndexEntry, skip: bool) {
        let entry = unread(entry, 0, if skip { SKIP } else { 0 });
        self.index.insert(path.to_vec(), entry);
    }

    /// `path` out of the index and off the disk.
    fn drop(&mut self, path: &[u8]) {
        self.unindexed.insert(path.to_vec());
        self.gone.insert(path.to_vec());
    }
}

/// The files of a worktree, and the index `repo` holds of them.
pub(crate) struct Files<'r> {
    repo: &'r git2::Repository,
    top: &'r Path,
    /// What the verb does, for its refusals.
    what: String,
    index: git2::Index,
    held: Entries,
    unmerged: Paths,
    /// The second the index was written in, which its entries are judged against.
    stamp: Option<i64>,
    cone: Option<Cone>,
}

impl<'r> Files<'r> {
    pub(crate) fn of(
        repo: &'r git2::Repository,
        place: &'r GitPlace,
        what: &str,
    ) -> Result<Self, GitError> {
        let mut index = repo.index().map_err(|e| failed("read the index", &e))?;
        named_well(&mut index)?;
        let mut files = Files {
            repo,
            top: &place.toplevel,
            what: what.to_string(),
            held: entries(&index),
            unmerged: unmerged(&index),
            stamp: index.path().and_then(Stamp::of).map(|stamp| stamp.second),
            index,
            cone: Cone::of(place)?,
        };
        files.present()?;
        Ok(files)
    }

    /// As git: in a sparse checkout, a file that is there though its entry says it is left out is a file like any other,
    /// so its text is compared before anything writes over it.
    fn present(&mut self) -> Result<(), GitError> {
        if !self.cone.as_ref().is_some_and(Cone::expects_none) {
            return Ok(());
        }
        let out: Vec<Vec<u8>> = (self.held.iter())
            .filter(|(_, entry)| skipped(entry))
            .map(|(path, _)| path.clone())
            .collect();
        for path in out {
            if self.stands(&path)? == Stands::File
                && let Some(entry) = self.held.get_mut(&path)
            {
                entry.flags_extended &= !SKIP;
                (self.index.add(entry)).map_err(|e| failed("write the index", &e))?;
            }
        }
        Ok(())
    }

    /// Whether a sparse checkout leaves `path` out.
    pub(crate) fn outside(&self, path: &[u8]) -> bool {
        self.cone.as_ref().is_some_and(|cone| !cone.holds(path))
    }

    /// Whether the entry of `path` says that no file is there: what `git commit -- <path>` and `git restore` leave alone. A
    /// file that is put back outside a sparse checkout is there.
    pub(crate) fn flagged(&self, path: &[u8]) -> bool {
        self.held.get(path).is_some_and(skipped)
    }

    /// Whether `path` is one `git add` and `git rm` leave alone whoever names it: outside a sparse checkout, whether or not
    /// a file is there, or [`Files::flagged`]. As git, one that the index does not hold and is a repository of its own is
    /// asked about with its slash: a file of no name in it, and then the folder.
    pub(crate) fn left_out(&self, path: &[u8]) -> bool {
        let held = self.held.contains_key(path) || self.unmerged.contains(path);
        let new = || !held && self.at(path).is_ok_and(|at| looking::repository(&at));
        match self.cone.is_some() && new() {
            true => self.outside(&[path, b"/"].concat()),
            false => self.outside(path) || self.flagged(path),
        }
    }

    fn refused(&self, paths: &Paths, why: &str) -> GitError {
        failed(&self.what, &format!("{}: {why}", named(paths)))
    }

    /// `path` under the top.
    fn at(&self, path: &[u8]) -> Result<PathBuf, GitError> {
        Ok(self.top.join(inside(path)?))
    }

    fn stands(&self, path: &[u8]) -> Result<Stands, GitError> {
        let whole = self.at(path)?;
        let rel = whole.strip_prefix(self.top).unwrap_or(&whole);
        let mut at = self.top.to_path_buf();
        for part in rel.components() {
            at.push(part);
            match std::fs::symlink_metadata(&at) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Stands::Nothing),
                Err(e) => return Err(failed(&format!("read {}", at.display()), &e)),
                Ok(meta) if meta.is_dir() => {}
                Ok(_) if at == whole => return Ok(Stands::File),
                Ok(_) => return Ok(Stands::Behind(at)),
            }
        }
        Ok(Stands::Folder)
    }

    /// `at`, a path of the disk, from the top.
    fn path_of(&self, at: &Path) -> Vec<u8> {
        let rel = at.strip_prefix(self.top).unwrap_or(at);
        gix::path::to_unix_separators_on_windows(gix::path::into_bstr(rel)).to_vec()
    }

    /// From the commit `from` to what `to` holds, as git moves between two (`twoway_merge`): a switch, a fast-forward, and
    /// a merge, a pick or a stash once `to` is what they make of `from`. What the index stages beside it stays; a file or
    /// a staged change that would be lost refuses it.
    pub(crate) fn forward(
        mut self,
        from: &Entries,
        to: &mut git2::Index,
        labels: Option<&Labels>,
    ) -> Result<(), GitError> {
        let plan = self.ahead(from, to, labels)?;
        self.done(plan, labels.map(|labels| (to, labels)))
    }

    /// What [`Files::forward`] does, nothing of it done yet.
    fn ahead(
        &mut self,
        from: &Entries,
        to: &mut git2::Index,
        labels: Option<&Labels>,
    ) -> Result<Plan, GitError> {
        let mut plan = Plan::default();
        if let Some(labels) = labels {
            self.parted(from, to, labels, &mut plan)?;
        }
        plan.conflicts = unmerged(to);
        let goal = entries(to);
        let (mut tracked, mut absent, mut staged) = (Paths::new(), Paths::new(), Paths::new());
        let paths: Paths = (from.keys().chain(goal.keys()).chain(self.held.keys()))
            .cloned()
            .collect();
        for path in paths {
            if plan.conflicts.contains(&path) {
                continue;
            }
            let (old, new, now) = (from.get(&path), goal.get(&path), self.held.get(&path));
            if alike(old, new) || now.is_some() && alike(now, new) {
                continue;
            }
            match (now, new) {
                (Some(now), _) if !alike(Some(now), old) => {
                    staged.insert(path);
                }
                (Some(now), Some(new)) => {
                    let skip = skipped(now);
                    // left out of the checkout, so only the index follows
                    match skip && self.cone.is_some() {
                        true => plan.set(&path, new, skip),
                        false => plan.put(&path, new, skip),
                    }
                    tracked.insert(path);
                }
                (Some(_), None) => {
                    plan.drop(&path);
                    tracked.insert(path);
                }
                (None, Some(_)) if old.is_some() => {
                    staged.insert(path);
                }
                (None, Some(new)) if self.outside(&path) => plan.set(&path, new, true),
                (None, Some(new)) => {
                    plan.put(&path, new, false);
                    absent.insert(path);
                }
                (None, None) => {
                    absent.insert(path);
                }
            }
        }
        for path in &plan.conflicts {
            match self.held.contains_key(path) {
                true => _ = tracked.insert(path.clone()),
                false if plan.renamed.contains(path) => {}
                false => _ = absent.insert(path.clone()),
            }
        }
        if !staged.is_empty() {
            return Err(self.refused(
                &staged,
                "staged changes, which this would lose: commit them or stash them first (specforge git stash push)",
            ));
        }
        self.unchanged(&tracked)?;
        self.free(&absent, &plan)?;
        self.narrow(&mut plan)?;
        Ok(plan)
    }

    /// Back to what `goal` holds, as git resets (`oneway_merge`): what the index holds beside it goes. With `lose`, every
    /// tracked file too, whatever changed in it (`reset --hard`); else only what is staged or in conflict goes back, and a
    /// file whose own change would be lost refuses it (`reset --merge`). An edit under `skip-worktree` or
    /// `assume-unchanged` that would be written over refuses either.
    pub(crate) fn back(mut self, goal: &Entries, lose: bool) -> Result<(), GitError> {
        let plan = self.backwards(goal, lose, &Paths::new())?;
        self.done(plan, None)
    }

    /// What [`Files::back`] does, nothing of it done yet. `first`: the files no index holds that go before it, as a disk
    /// lists them.
    fn backwards(&mut self, goal: &Entries, lose: bool, first: &Paths) -> Result<Plan, GitError> {
        let mut plan = Plan::default();
        let (mut tracked, mut absent) = (Paths::new(), Paths::new());
        let changed = match lose {
            true => {
                let mut changed = self.changed(None)?;
                let misspelt = self.misspelt(&mut self.held.values())?;
                changed.extend(misspelt.into_iter().map(|path| (path, true)));
                // one of them may be the file of an entry that is spelled another way, in its accents or its case: it is not
                // there by then
                let composed = composes(self.repo);
                let gone: BTreeSet<_> = first.iter().map(|path| folded(path, composed)).collect();
                let mut disk = Disk::of(self.repo);
                let twice = (self.held.keys())
                    .filter(|path| gone.contains(&folded(path, composed)))
                    .filter(|path| disk.name(path).is_some_and(|here| first.contains(&here)));
                changed.extend(twice.map(|path| (path.clone(), true)));
                changed
            }
            false => BTreeMap::new(),
        };
        let paths: Paths = (goal.keys().chain(self.held.keys()).chain(&self.unmerged))
            .cloned()
            .collect();
        for path in paths {
            let (new, now) = (goal.get(&path), self.held.get(&path));
            if self.unmerged.contains(&path) {
                match new {
                    Some(new) => plan.put(&path, new, false),
                    None => plan.drop(&path),
                }
                continue;
            }
            match (now, new) {
                (Some(now), Some(new)) if same(now, new) => {
                    if !skipped(now) && changed.contains_key(&path) {
                        plan.put(&path, new, false);
                        plan.index.insert(path, copied(now));
                    }
                }
                (Some(now), new) => {
                    let skip = skipped(now);
                    if !lose || skip || now.flags & ASSUMED != 0 {
                        tracked.insert(path.clone());
                    }
                    match new {
                        None => plan.drop(&path),
                        Some(new) if skip && self.cone.is_some() => plan.set(&path, new, skip),
                        Some(new) => plan.put(&path, new, skip),
                    }
                }
                (None, Some(new)) if self.outside(&path) => plan.set(&path, new, true),
                (None, Some(new)) => {
                    plan.put(&path, new, false);
                    absent.insert(path);
                }
                (None, None) => {}
            }
        }
        self.unchanged(&tracked)?;
        if !lose {
            self.free(&absent, &plan)?;
        }
        self.narrow(&mut plan)?;
        Ok(plan)
    }

    /// The index alone as `goal` has it (`reset --mixed`): an entry it already has keeps what it says of its file, and one
    /// that is left out stays so.
    pub(crate) fn unstaged(mut self, goal: &Entries) -> Result<(), GitError> {
        let mut plan = Plan::default();
        for (path, new) in goal {
            match self.held.get(path) {
                Some(now) if same(now, new) && !self.unmerged.contains(path) => {}
                now => plan.set(path, new, now.map_or(self.outside(path), skipped)),
            }
        }
        plan.unindexed = (self.held.keys().chain(&self.unmerged))
            .filter(|path| !goal.contains_key(*path))
            .cloned()
            .collect();
        self.indexed(&plan)?;
        self.saved()
    }

    /// `paths` out of the index, and off the disk unless `cached` (`git rm`).
    pub(crate) fn removed(mut self, paths: &Paths, cached: bool) -> Result<(), GitError> {
        let mut plan = Plan {
            unindexed: paths.clone(),
            ..Plan::default()
        };
        if !cached {
            let links: Paths = (paths.iter())
                .filter(|path| self.held.get(*path).is_some_and(is_link))
                .cloned()
                .collect();
            if !links.is_empty() {
                return Err(self.refused(
                    &links,
                    "a repository of its own, whose files are never removed: take only its entry out, with specforge \
                     git rm --cached",
                ));
            }
            for (n, path) in paths.iter().enumerate() {
                let why = match self.stands(path)? {
                    Stands::Behind(above) if above.is_symlink() => "is beyond a symbolic link",
                    // as git, which gives up on the first and goes past a later one
                    Stands::Folder if n == 0 => {
                        "is a folder now, with files the index does not hold"
                    }
                    _ => continue,
                };
                return Err(GitError(format!(
                    "{} {why}: it is not removed",
                    printable(&String::from_utf8_lossy(path))
                )));
            }
            plan.gone = paths.clone();
        }
        let left = self.taken_off(&plan)?;
        left.map_or(Ok(()), Err)
    }
}

/// `paths` for a person to read: the first few, and how many more.
fn named(paths: &Paths) -> String {
    const SHOWN: usize = 5;
    let mut out: Vec<String> = (paths.iter().take(SHOWN))
        .map(|path| printable(&String::from_utf8_lossy(path)).to_string())
        .collect();
    if paths.len() > SHOWN {
        out.push(format!("{} more", paths.len() - SHOWN));
    }
    out.join(", ")
}
