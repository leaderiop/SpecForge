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

use crate::failed;

mod carrying;
mod cone;
mod fresh;
mod restoring;
mod stashing;
pub(crate) use carrying::{Way, converted};
use cone::Cone;
pub(crate) use fresh::{clone_into, worktree_at, worktree_gone};
pub(crate) use stashing::{pop as stash_popped, push as stash_pushed};

/// The entries of an index or of a tree, by path, but those in conflict.
pub(crate) type Entries = BTreeMap<Vec<u8>, git2::IndexEntry>;
pub(crate) type Paths = BTreeSet<Vec<u8>>;

const LINK: u32 = 0o160000;
/// Why a file of the person's refuses the one that would go there.
const LEFT: &str =
    "untracked, and this would write over it or remove it: move it away, or commit it first";

/// What a conflict's file is named after, where another thing stands at its path.
fn renamed(path: &[u8], label: &str) -> Vec<u8> {
    let mut name = path.to_vec();
    name.push(b'~');
    name.extend(label.replace('/', "_").into_bytes());
    name
}

const SKIP: u16 = git2::IndexEntryExtendedFlag::SKIP_WORKTREE.bits();
const LATER: u16 = git2::IndexEntryExtendedFlag::INTENT_TO_ADD.bits();
const ASSUMED: u16 = git2::IndexEntryFlag::VALID.bits();
const STAGES: u16 = 0x3000;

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

/// `commit`'s tree as an index of its own; empty for none, a branch without a commit.
pub(crate) fn tree_of(commit: Option<&git2::Commit<'_>>) -> Result<git2::Index, GitError> {
    let read = |e: git2::Error| failed("read a commit's files", &e);
    let mut index = git2::Index::new().map_err(read)?;
    if let Some(commit) = commit {
        let tree = commit.tree().map_err(read)?;
        index.read_tree(&tree).map_err(read)?;
    }
    Ok(index)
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
fn copied(entry: &git2::IndexEntry) -> git2::IndexEntry {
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

/// Whether the file `meta` is of is the one `entry` was read from, by what git compares without opening it.
fn read_as(entry: &git2::IndexEntry, meta: &std::fs::Metadata) -> bool {
    let time = (meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|since| i32::try_from(since.as_secs()).ok());
    #[cfg(unix)]
    let same = {
        use std::os::unix::fs::MetadataExt as _;
        // an index keeps the low half of each
        entry.ino == meta.ino() as u32 && i64::from(entry.ctime.seconds()) == meta.ctime()
    };
    #[cfg(not(unix))]
    let same = true;
    same && time == Some(entry.mtime.seconds()) && u64::from(entry.file_size) == meta.len()
}

/// The names a conflict's markers give its sides.
pub(crate) struct Labels {
    pub(crate) base: String,
    pub(crate) ours: String,
    pub(crate) theirs: String,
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
    /// Written on the disk and in the index as conflicts.
    conflicts: Paths,
    /// Those of them a side of which is a repository's commit: no file is written there.
    links: Paths,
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
    cone: Option<Cone>,
}

impl<'r> Files<'r> {
    pub(crate) fn of(
        repo: &'r git2::Repository,
        place: &'r GitPlace,
        what: &str,
    ) -> Result<Self, GitError> {
        let index = repo.index().map_err(|e| failed("read the index", &e))?;
        let mut files = Files {
            repo,
            top: &place.toplevel,
            what: what.to_string(),
            held: entries(&index),
            unmerged: unmerged(&index),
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

    /// Whether `path` is one git leaves alone whoever names it: outside a sparse checkout, or under `skip-worktree`.
    pub(crate) fn left_out(&self, path: &[u8]) -> bool {
        self.outside(path) || self.held.get(path).is_some_and(skipped)
    }

    fn refused(&self, paths: &Paths, why: &str) -> GitError {
        failed(&self.what, &format!("{}: {why}", named(paths)))
    }

    /// `path` under the top, each of its parts a name and none of them git's own folder.
    fn at(&self, path: &[u8]) -> Result<PathBuf, GitError> {
        let outside = || {
            let path = String::from_utf8_lossy(path);
            GitError(format!(
                "{} is no path inside the worktree",
                printable(&path)
            ))
        };
        let rel = gix::path::try_from_byte_slice(path).map_err(|_| outside())?;
        let plain = |part: std::path::Component<'_>| matches!(part, std::path::Component::Normal(name) if !name.eq_ignore_ascii_case(".git"));
        match rel.components().all(plain) && !path.is_empty() {
            true => Ok(self.top.join(rel)),
            false => Err(outside()),
        }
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

    /// Those of `paths` (every one the index holds, for none) whose file is not as the index says, whatever flag its entry
    /// has, and whether something is there.
    fn changed(&mut self, paths: Option<&Paths>) -> Result<BTreeMap<Vec<u8>, bool>, GitError> {
        let compare = |e: git2::Error| failed("compare the files with the index", &e);
        let mut options = git2::DiffOptions::new();
        options
            .update_index(false)
            .include_typechange(true)
            .ignore_submodules(true)
            .disable_pathspec_match(true);
        if let Some(paths) = paths {
            if paths.is_empty() {
                return Ok(BTreeMap::new());
            }
            for path in paths {
                options.pathspec(path.as_slice()).map_err(compare)?;
            }
        }
        // libgit2 takes a flagged entry for unchanged and looks at no file of it
        let flagged: Vec<git2::IndexEntry> = (self.held.values())
            .filter(|entry| skipped(entry) || entry.flags & ASSUMED != 0)
            .filter(|entry| paths.is_none_or(|paths| paths.contains(&entry.path)))
            .map(copied)
            .collect();
        for entry in &flagged {
            let mut plain = copied(entry);
            plain.flags &= !ASSUMED;
            plain.flags_extended &= !SKIP;
            self.index.add(&plain).map_err(compare)?;
        }
        let found = self
            .repo
            .diff_index_to_workdir(Some(&self.index), Some(&mut options));
        for entry in &flagged {
            self.index.add(entry).map_err(compare)?;
        }
        let mut out = BTreeMap::new();
        for delta in found.map_err(compare)?.deltas() {
            let Some(path) = delta.old_file().path_bytes().map(<[u8]>::to_vec) else {
                continue;
            };
            let there =
                delta.status() != git2::Delta::Deleted || self.stands(&path)? != Stands::Nothing;
            out.insert(path, there);
        }
        // as git, which never looks into a flagged file: one written since the index last read it may be the person's
        for entry in &flagged {
            if let Ok(meta) = std::fs::symlink_metadata(self.at(&entry.path)?)
                && !meta.is_dir()
                && !read_as(entry, &meta)
            {
                out.insert(entry.path.clone(), true);
            }
        }
        Ok(out)
    }

    /// Refused where one of `paths` holds what the index does not: a write would lose it.
    fn unchanged(&mut self, paths: &Paths) -> Result<(), GitError> {
        let edited: Paths = (self.changed(Some(paths))?.into_iter())
            .filter_map(|(path, there)| there.then_some(path))
            .collect();
        match edited.is_empty() {
            true => Ok(()),
            false => Err(self.refused(
                &edited,
                "local changes the index does not hold, which this would lose: commit them or stash them (specforge git \
                 stash push), or put the file back (specforge git restore)",
            )),
        }
    }

    /// What of the person's stands where a file that `paths` name would go: a file or a link the index does not hold, a
    /// folder with one in it. As git, one the ignore rules name is nobody's.
    fn in_the_way(&self, path: &[u8], plan: &Plan) -> Result<Option<Vec<u8>>, GitError> {
        let at = match self.stands(path)? {
            Stands::Nothing => return Ok(None),
            Stands::File => path.to_vec(),
            Stands::Behind(above) => self.path_of(&above),
            // the folder is the repository's own, whatever it holds: only its entry comes
            Stands::Folder if plan.write.get(path).is_some_and(is_link) => return Ok(None),
            Stands::Folder => return self.untracked_under(path, plan),
        };
        Ok((!self.known(&at, plan) && !self.ignored(&at)?).then_some(at))
    }

    /// Whether the index holds `path`, under its name or, where the disk takes the two for one, in another case.
    fn known(&self, path: &[u8], plan: &Plan) -> bool {
        let folded = |other: &Vec<u8>| other.eq_ignore_ascii_case(path);
        plan.gone.contains(path)
            || self.held.contains_key(path)
            || self.folds() && self.held.keys().any(folded)
    }

    fn folds(&self) -> bool {
        (self.repo.config())
            .and_then(|config| config.get_bool("core.ignorecase"))
            .unwrap_or(false)
    }

    fn ignored(&self, path: &[u8]) -> Result<bool, GitError> {
        (self.repo.is_path_ignored(gix::path::from_byte_slice(path)))
            .map_err(|e| failed("read the ignore rules", &e))
    }

    /// The first file under the folder at `path` that is neither the index's to lose nor ignored.
    fn untracked_under(&self, path: &[u8], plan: &Plan) -> Result<Option<Vec<u8>>, GitError> {
        let dir = self.at(path)?;
        let read = |e: std::io::Error| failed(&format!("read {}", dir.display()), &e);
        let mut below = Vec::new();
        for entry in std::fs::read_dir(&dir).map_err(read)? {
            let entry = entry.map_err(read)?;
            let mut at = path.to_vec();
            at.push(b'/');
            at.extend(entry.file_name().as_encoded_bytes());
            below.push((at, entry.file_name(), entry.file_type().map_err(read)?));
        }
        below.sort_by(|a, b| a.0.cmp(&b.0));
        for (at, name, kind) in below {
            if name.eq_ignore_ascii_case(".git") {
                return Ok(Some(path.to_vec()));
            }
            if self.ignored(&at)? {
                continue;
            }
            match kind.is_dir() {
                true => {
                    if let Some(found) = self.untracked_under(&at, plan)? {
                        return Ok(Some(found));
                    }
                }
                false if plan.gone.contains(&at) => {}
                false => return Ok(Some(at)),
            }
        }
        Ok(None)
    }

    /// Whether a repository of its own is in the folder at `path`, whatever ignores it.
    fn repository_under(&self, dir: &Path) -> Result<bool, GitError> {
        let read = |e: std::io::Error| failed(&format!("read {}", dir.display()), &e);
        for entry in std::fs::read_dir(dir).map_err(read)? {
            let entry = entry.map_err(read)?;
            if entry.file_name().eq_ignore_ascii_case(".git")
                || entry.file_type().map_err(read)?.is_dir()
                    && self.repository_under(&entry.path())?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Refused where a file of `plan` would go over what the person has there and the index does not hold.
    fn free(&self, paths: &Paths, plan: &Plan) -> Result<(), GitError> {
        let mut found = Paths::new();
        for path in paths {
            found.extend(self.in_the_way(path, plan)?);
        }
        match found.is_empty() {
            true => Ok(()),
            false => Err(self.refused(&found, LEFT)),
        }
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
        self.done(plan, Some((to, labels)))
    }

    /// A conflict between a file and a repository's commit, as git leaves it: the file takes another name, so each side
    /// is somewhere.
    fn parted(
        &self,
        to: &mut git2::Index,
        labels: &Labels,
        plan: &mut Plan,
    ) -> Result<(), GitError> {
        for path in unmerged(to) {
            let at = gix::path::from_byte_slice(&path);
            let (ours, theirs) = (to.get_path(at, 2), to.get_path(at, 3));
            let (stage, mut file, label) = match (ours, theirs) {
                (Some(ours), Some(theirs)) if is_link(&ours) && !is_link(&theirs) => {
                    (3, theirs, &labels.theirs)
                }
                (Some(ours), Some(theirs)) if !is_link(&ours) && is_link(&theirs) => {
                    (2, ours, &labels.ours)
                }
                _ => continue,
            };
            let moved = |e: git2::Error| failed(&self.what, &e);
            to.remove(at, stage).map_err(moved)?;
            file.path = renamed(&path, label);
            to.add(&file).map_err(moved)?;
            if self.held.get(&path).is_some_and(|now| !is_link(now)) {
                plan.gone.insert(path.clone());
            }
            plan.links.insert(path);
        }
        Ok(())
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
            self.parted(to, labels, &mut plan)?;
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
                true => tracked.insert(path.clone()),
                false => absent.insert(path.clone()),
            };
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
        let plan = self.backwards(goal, lose)?;
        self.done(plan, None)
    }

    fn backwards(&mut self, goal: &Entries, lose: bool) -> Result<Plan, GitError> {
        let mut plan = Plan::default();
        let (mut tracked, mut absent) = (Paths::new(), Paths::new());
        let changed = match lose {
            true => {
                let mut changed = self.changed(None)?;
                let misspelt = self.misspelt(&mut self.held.values())?;
                changed.extend(misspelt.into_iter().map(|path| (path, true)));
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
        // the files first, as git: one that cannot go before any went leaves everything as it was
        let left = self.off(&plan.gone)?;
        self.indexed(&plan)?;
        self.saved()?;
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
