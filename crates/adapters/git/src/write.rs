//! The `Git` port's writes (ADR 0339 D5). A commit's text is made by gix; what writes an object, moves a ref, or meets
//! the index or the working tree is libgit2's (`git2`, built from source), because gix 0.84.0 has no worktree-to-index
//! pipeline (ignore rules under a directory, filters) and no checkout over an existing tree. Neither runs a program:
//! a hook is the caller's to run, through the Process port.

use std::path::Path;

use specforge_effects::git::{
    Author, Committed, DiffQuery, DiffSide, Git as _, GitError, GitPlace, HandedMessage, Planned,
    Recording, Removal, Sha,
};

use crate::files::{Files, Paths, announced, head_commit};
use crate::head::{HeldHead, head_of, oid};
use crate::held::{Held, under};
use crate::{Gix, failed, id, open};

/// A write only in a repository this user owns: one another user owns is read with reduced trust, and git refuses to
/// change it.
pub(crate) fn owned(place: &GitPlace) -> Result<(), GitError> {
    match gix::sec::Trust::from_path_ownership(&place.git_dir) {
        Ok(gix::sec::Trust::Full) => Ok(()),
        _ => Err(GitError(format!(
            "{} belongs to another user: git changes only a repository its user owns",
            place.git_dir.display()
        ))),
    }
}

/// The operation in progress in this worktree that no write of the port continues or may end: a rebase, an `am`, a
/// bisect, or a sequencer (a cherry-pick or revert of several commits), as git's own state files say. A write in the
/// middle of one (a commit at a rebase's `edit` stop) would end it and lose its todo list.
pub(crate) fn foreign_operation(place: &GitPlace) -> Option<&'static str> {
    let at = |name: &str| place.git_dir.join(name).exists();
    if at("rebase-apply") {
        Some(if at("rebase-apply/applying") {
            "an am"
        } else {
            "a rebase"
        })
    } else if at("rebase-merge") {
        Some("a rebase")
    } else if at("BISECT_LOG") {
        Some("a bisect")
    } else if at("sequencer") {
        Some(SEQUENCER)
    } else {
        None
    }
}

/// A sequencer's [`foreign_operation`], which `cherry-pick --quit` and `revert --quit` end.
pub(crate) const SEQUENCER: &str = "a cherry-pick or revert of several commits";

/// A write only where [`owned`] and with no [`foreign_operation`] in progress.
pub(crate) fn writable(place: &GitPlace) -> Result<(), GitError> {
    owned(place)?;
    match foreign_operation(place) {
        Some(SEQUENCER) => Err(GitError(format!(
            "{SEQUENCER} is in progress: finish it with git, or end it with specforge git cherry-pick --quit \
             (specforge git revert --quit) first"
        ))),
        Some(operation) => Err(GitError(format!(
            "{operation} is in progress: finish or abort it with git first"
        ))),
        None => Ok(()),
    }
}

/// `object` in the store. libgit2 writes it, never gix: a write that is killed leaves `tmp_…`, which `git gc` clears,
/// where gix's `.tmp…` stays for good.
pub(crate) fn stored(
    place: &GitPlace,
    object: &impl gix::objs::WriteTo,
    what: &str,
) -> Result<Sha, GitError> {
    let mut text = Vec::new();
    object.write_to(&mut text).map_err(|e| failed(what, &e))?;
    let kind = match object.kind() {
        gix::objs::Kind::Commit => git2::ObjectType::Commit,
        gix::objs::Kind::Tag => git2::ObjectType::Tag,
        gix::objs::Kind::Tree => git2::ObjectType::Tree,
        gix::objs::Kind::Blob => git2::ObjectType::Blob,
    };
    let id = libgit2(place)?
        .odb()
        .and_then(|store| store.write(kind, &text))
        .map_err(|e| failed(what, &e))?;
    Ok(Sha::new(id.to_string()))
}

/// The repository at `place` through libgit2, once [`owned`], to read.
pub(crate) fn libgit2_read(place: &GitPlace) -> Result<git2::Repository, GitError> {
    owned(place)?;
    git2::Repository::open(&place.toplevel).map_err(|e| failed("open the repository", &e))
}

/// The repository at `place` through libgit2, once [`writable`].
pub(crate) fn libgit2(place: &GitPlace) -> Result<git2::Repository, GitError> {
    writable(place)?;
    libgit2_read(place)
}

/// The repository at `place` through gix, once [`writable`].
pub(crate) fn gix_owned(place: &GitPlace) -> Result<gix::Repository, GitError> {
    writable(place)?;
    open(place)
}

/// The files of a merge, squash, cherry-pick or revert a commit concludes, which git removes once it is recorded. Never
/// libgit2's `cleanup_state`, which also deletes a rebase's, a bisect's and a sequencer's.
const CONCLUDED: [&str; 7] = [
    "MERGE_HEAD",
    "MERGE_MSG",
    "MERGE_MODE",
    "SQUASH_MSG",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "AUTO_MERGE",
];

/// End the merge, cherry-pick or revert in progress in this worktree: its own files go, nothing else.
pub(crate) fn conclude(place: &GitPlace) -> Result<(), GitError> {
    for name in CONCLUDED {
        match std::fs::remove_file(place.git_dir.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(failed("end the operation the commit concludes", &e));
            }
            _ => {}
        }
    }
    Ok(())
}

/// `message` for a commit's hooks, in a file of this commit's own; and where git leaves the last one it wrote
/// (`COMMIT_EDITMSG`), for a hook that reads or edits that one.
pub(crate) fn hand_message(place: &GitPlace, message: &str) -> Result<HandedMessage, GitError> {
    owned(place)?;
    HandedMessage::new(&place.git_dir, message)
        .map_err(|e| failed("hand the message to its hook", &e))
}

/// `git rm`: the entries at `paths` out of the index and, unless cached, their files off the disk; nothing changes
/// when a path is refused. A file is removed only below real directories of the worktree, never through a link.
pub(crate) fn remove(
    place: &GitPlace,
    paths: &[String],
    removal: Removal,
) -> Result<Vec<String>, GitError> {
    under(place, "remove the files", |repo| {
        removed(repo, place, paths, removal)
    })
}

fn removed(
    repo: &git2::Repository,
    place: &GitPlace,
    paths: &[String],
    removal: Removal,
) -> Result<Vec<String>, GitError> {
    let worktree = Files::of(repo, place, "remove the files")?;
    let index = repo.index().map_err(|e| failed("read the index", &e))?;
    let mut files: Paths = index.iter().map(|entry| entry.path).collect();
    drop(index);
    let mut specs = pathspecs(paths)?;
    if let Some(spec) = specs.unmatched(&files)
        && !removal.ignore_unmatch
    {
        return Err(GitError(format!("{spec} did not match any files")));
    }
    files.retain(|path| !worktree.left_out(path));
    if let Some(spec) = specs.unmatched(&files)
        && !removal.ignore_unmatch
    {
        return Err(only_left_out(spec));
    }
    let mut removed = Paths::new();
    for file in files {
        let Some(named) = specs.named(&file) else {
            continue;
        };
        if named.whole && !removal.recursive {
            return Err(GitError(format!(
                "not removing {} recursively without -r",
                named.spec
            )));
        }
        removed.insert(file);
    }
    if !removal.force {
        for path in &removed {
            refuse_changed(repo, path, removal.cached)?;
        }
    }
    worktree.removed(&removed, removal.cached)?;
    Ok((removed.iter())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect())
}

/// git's pathspecs, parsed and matched by gix and combined as git combines them: a file is named when a spec names
/// it and no exclude (`:!x`) does, and when every spec is an exclude, every file the excludes leave. A spec is a path
/// (a file, or a directory and what is under it, `.` the whole tree), a glob, or magic such as `:(glob)**/*.spec`.
pub(crate) struct Pathspecs {
    texts: Vec<String>,
    all: gix::pathspec::Search,
    /// Each spec that is no exclude, on its own, with its place in `texts`.
    each: Vec<(usize, gix::pathspec::Search)>,
}

/// How a file is named: by which spec, and whether as one under the directory the spec names (`whole`).
pub(crate) struct Named<'a> {
    pub(crate) spec: &'a str,
    pub(crate) whole: bool,
}

pub(crate) fn pathspecs(texts: &[String]) -> Result<Pathspecs, GitError> {
    let refused =
        |text: &str, e: &dyn std::fmt::Display| GitError(format!("{text} is not a pathspec: {e}"));
    let search = |text: &str, specs: Vec<gix::pathspec::Pattern>| {
        gix::pathspec::Search::from_specs(specs, None, Path::new("")).map_err(|e| refused(text, &e))
    };
    let mut patterns = Vec::new();
    for text in texts {
        let mut pattern = gix::pathspec::parse(text.as_bytes(), gix::pathspec::Defaults::default())
            .map_err(|e| refused(text, &e))?;
        pattern
            .normalize(Path::new(""), Path::new(""))
            .map_err(|e| refused(text, &e))?;
        // gix keeps the whole tree (`.`) as the text ".", a prefix no path has: an empty path matches every one
        if pattern.is_nil() {
            pattern = gix::pathspec::Pattern::from_literal(&[], pattern.signature);
        }
        patterns.push(pattern);
    }
    let mut each = Vec::new();
    for (at, pattern) in patterns.iter().enumerate() {
        if !pattern.is_excluded() {
            each.push((at, search(&texts[at], vec![pattern.clone()])?));
        }
    }
    Ok(Pathspecs {
        all: search(&texts.join(" "), patterns)?,
        texts: texts.to_vec(),
        each,
    })
}

fn named_by(search: &mut gix::pathspec::Search, path: &[u8]) -> Option<(usize, bool)> {
    use gix::pathspec::search::MatchKind;
    search
        .pattern_matching_relative_path(path.into(), Some(false), &mut |_, _, _, _| false)
        .filter(|found| !found.is_excluded())
        .map(|found| {
            (
                found.sequence_number,
                matches!(found.kind, MatchKind::Prefix | MatchKind::Always),
            )
        })
}

impl Pathspecs {
    /// Whether the file at `path` (relative to the top) is one the pathspecs name.
    pub(crate) fn matches(&mut self, path: &[u8]) -> bool {
        named_by(&mut self.all, path).is_some()
    }

    /// The spec that names the file at `path`, if one does and no exclude takes it back.
    pub(crate) fn named(&mut self, path: &[u8]) -> Option<Named<'_>> {
        let (at, whole) = named_by(&mut self.all, path)?;
        Some(Named {
            // past the last spec: the whole tree that only excludes leave
            spec: self.texts.get(at).map_or(".", String::as_str),
            whole,
        })
    }

    /// The first spec, excludes aside, that names none of `files` on its own (git's "did not match any files").
    pub(crate) fn unmatched(&mut self, files: &Paths) -> Option<&str> {
        for (at, search) in &mut self.each {
            if !files.iter().any(|file| named_by(search, file).is_some()) {
                return Some(&self.texts[*at]);
            }
        }
        None
    }
}

/// That every file `spec` names is one git leaves out of the worktree.
pub(crate) fn only_left_out(spec: &str) -> GitError {
    GitError(format!(
        "{spec} names only files left out of the worktree (a sparse checkout, or skip-worktree), which are not \
         touched: take them in first with git (git sparse-checkout add, or git update-index with no-skip-worktree)"
    ))
}

/// Refused as `git rm` refuses without `-f`: a file whose index differs from `HEAD` and from the disk, or (unless
/// `cached`, which keeps the file) either one. A conflicted file is removed whatever its sides hold.
fn refuse_changed(repo: &git2::Repository, path: &[u8], cached: bool) -> Result<(), GitError> {
    use git2::Status;
    let mode =
        |index: git2::Index| (index.get_path(gix::path::from_byte_slice(path), 0)).map(|e| e.mode);
    let link = repo.index().ok().and_then(mode) == Some(0o160000);
    // as git: a folder where the file was is the same as no file
    let at = (repo.workdir()).map(|top| top.join(gix::path::from_byte_slice(path)));
    if !link && at.is_some_and(|at| at.is_dir() && !at.is_symlink()) {
        return Ok(());
    }
    let status = repo.status_file(gix::path::from_byte_slice(path));
    let path = String::from_utf8_lossy(path);
    let status = status.map_err(|e| failed(&format!("read {path}'s status"), &e))?;
    if status.contains(Status::CONFLICTED) {
        return Ok(());
    }
    let staged = status.intersects(
        Status::INDEX_NEW
            | Status::INDEX_MODIFIED
            | Status::INDEX_RENAMED
            | Status::INDEX_TYPECHANGE,
    );
    // as git: a repository that holds its own `.git` has nowhere else to be, so it always has something to lose
    let own = || (repo.workdir()).is_some_and(|top| top.join(&*path).join(".git").is_dir());
    let local = status.intersects(Status::WT_MODIFIED | Status::WT_TYPECHANGE) || link && own();
    let refused = if cached {
        staged && local
    } else {
        staged || local
    };
    if !refused {
        return Ok(());
    }
    let what = match (staged, local) {
        (true, true) => "staged content different from both the file and HEAD",
        (true, false) => "changes staged in the index",
        _ => "local modifications",
    };
    Err(GitError(format!(
        "{path} has {what}: remove it with specforge git rm -f -- {path}, or keep the file with \
         specforge git rm --cached -- {path}"
    )))
}

/// Refused while the index of `repo` holds a conflict: a commit has no place for one.
pub(crate) fn settled(repo: &git2::Repository) -> Result<(), GitError> {
    let index = repo.index().map_err(|e| failed("read the index", &e))?;
    match index.has_conflicts() {
        true => Err(GitError(
            "the index holds a conflict: resolve it and stage the files first".into(),
        )),
        false => Ok(()),
    }
}

/// Refused while the commit at `place` concludes something, which some paths alone cannot.
pub(crate) fn partial(place: &GitPlace) -> Result<(), GitError> {
    use git2::RepositoryState::{CherryPick, Merge, Revert};
    match libgit2_read(place)?.state() {
        Merge | CherryPick | Revert => Err(GitError(
            "a merge, cherry-pick or revert is in progress: it is concluded by a commit of the whole index, not of \
             some paths"
                .into(),
        )),
        _ => Ok(()),
    }
}

/// The commits one made at `place` now goes on: `HEAD`'s, and `MERGE_HEAD`'s of a merge it concludes.
fn parents(place: &GitPlace) -> Result<Vec<Sha>, GitError> {
    let mut repo = libgit2_read(place)?;
    let mut parents: Vec<Sha> = head_of(&repo).into_iter().collect();
    if repo.state() == git2::RepositoryState::Merge {
        repo.mergehead_foreach(|oid| {
            parents.push(Sha::new(oid.to_string()));
            true
        })
        .map_err(|e| failed("read MERGE_HEAD", &e))?;
    }
    Ok(parents)
}

/// The index of `repo` as it is on the disk, where a hook may have written it.
fn reread(repo: &git2::Repository) -> Result<(), GitError> {
    (repo.index().and_then(|mut index| index.read(true))).map_err(|e| failed("read the index", &e))
}

/// What a commit of the index `held` records, or of the one at `own`, that of a commit of some paths.
pub(crate) fn planned(
    held: &Held,
    own: Option<&Path>,
    recording: &Recording,
) -> Result<Planned, GitError> {
    let (place, repo) = (&held.place, &held.repo);
    let read = |e: git2::Error| failed("read the index", &e);
    let tree = match own {
        Some(own) => written_tree(repo, &mut git2::Index::open(own).map_err(read)?)?,
        None => {
            reread(repo)?;
            settled(repo)?;
            index_tree(repo)?
        }
    };
    let state = libgit2_read(place)?;
    let author = match (&recording.author_of, state.state()) {
        (Some(sha), _) => Some(repo.find_commit(oid(sha)?)),
        // as git: a cherry-pick somebody resolved is still its author's
        (None, git2::RepositoryState::CherryPick) => {
            let picked = state.revparse_single("CHERRY_PICK_HEAD");
            Some(picked.and_then(|picked| picked.peel_to_commit()))
        }
        _ => None,
    };
    let author = match author {
        Some(commit) => author_of(&commit.map_err(|e| failed("read who wrote the commit", &e))?)?,
        None => configured_author(place)?,
    };
    let head = tree_id(repo, head_commit(repo)?.as_ref())?;
    Ok(Planned {
        nothing: !recording.allow_empty
            && state.state() != git2::RepositoryState::Merge
            && tree == head,
        tree: Sha::new(tree.to_string()),
        parents: parents(place)?,
        author,
        action: match state.state() {
            _ if head_commit(repo)?.is_none() => "commit (initial)",
            git2::RepositoryState::Merge => "commit (merge)",
            git2::RepositoryState::CherryPick => "commit (cherry-pick)",
            _ => "commit",
        }
        .into(),
        unfinished: false,
    })
}

/// The tree of `commit`, the empty one of none.
fn tree_id(
    repo: &git2::Repository,
    commit: Option<&git2::Commit<'_>>,
) -> Result<git2::Oid, GitError> {
    match commit {
        Some(commit) => Ok(commit.tree_id()),
        None => {
            let empty = git2::Index::new().and_then(|mut empty| empty.write_tree_to(repo));
            empty.map_err(|e| failed("write the empty tree", &e))
        }
    }
}

/// `planned` recorded as a commit, under the lock of the index `held`.
pub(crate) fn commit(
    gix_port: &Gix,
    held: &Held,
    message: &str,
    planned: &Planned,
) -> Result<Committed, GitError> {
    let place = &held.place;
    let heads = libgit2_read(place)?;
    let head = HeldHead::of(&heads, place, "commit")?;
    if planned.nothing {
        return Err(nothing());
    }
    if parents(place)? != planned.parents {
        return Err(GitError(
            "HEAD, or the merge in progress, is not what it was when this commit began: a hook or another git changed \
             it meanwhile, so nothing is committed: look at specforge git status, then commit again"
                .into(),
        ));
    }
    // the index this puts in place, as the hooks left it
    reread(&held.repo)?;
    index_tree(&held.repo)?;
    let committed = record(
        gix_port,
        place,
        oid(&planned.tree)?,
        head,
        message,
        planned.parents.clone(),
        true,
        &planned.author,
        &planned.action,
    )?;
    // as git: a commit ends what the files describe (a merge, a cherry-pick, a revert), a squash's SQUASH_MSG too
    if !planned.unfinished {
        conclude(place)?;
    }
    Ok(committed)
}

/// Who the configuration of `place`, or the environment, names as the author of a commit made now.
pub(crate) fn configured_author(place: &GitPlace) -> Result<Author, GitError> {
    let repo = open(place)?;
    let author = repo.author().ok_or_else(nobody)?;
    let author = author.map_err(|e| failed("read the author", &e))?;
    Ok(Author {
        name: author.name.to_string(),
        email: author.email.to_string(),
        time: author.time.to_string(),
    })
}

fn nothing() -> GitError {
    GitError(
        "nothing to commit: the index matches HEAD (stage a change, or allow an empty commit)"
            .into(),
    )
}

fn nobody() -> GitError {
    GitError("no identity is configured to commit as (user.name, user.email)".into())
}

/// The author of `commit`, its time as git writes one.
pub(crate) fn author_of(commit: &git2::Commit<'_>) -> Result<Author, GitError> {
    let who = commit.author();
    let offset = who.when().offset_minutes().saturating_mul(60);
    // `write_to`, not `Display`: an offset past ±99 hours (a hostile commit's) is an error, never a panic.
    let mut time = Vec::new();
    gix::date::Time::new(who.when().seconds(), offset)
        .write_to(&mut time)
        .map_err(|e| failed("write the commit's author time", &e))?;
    Ok(Author {
        name: String::from_utf8_lossy(who.name_bytes()).into_owned(),
        email: String::from_utf8_lossy(who.email_bytes()).into_owned(),
        time: String::from_utf8_lossy(&time).into_owned(),
    })
}

/// `index` as a tree, without what it only announces (`git add -N`), as git records one. Refused where it names what this
/// repository does not have: a commit of it could not be read again.
pub(crate) fn written_tree(
    repo: &git2::Repository,
    index: &mut git2::Index,
) -> Result<git2::Oid, GitError> {
    let at = |e: git2::Error| failed("write the index's tree", &e);
    let tree = if index.iter().any(|entry| announced(&entry)) {
        let mut staged = git2::Index::new().map_err(at)?;
        for entry in index.iter().filter(|entry| !announced(entry)) {
            staged.add(&entry).map_err(at)?;
        }
        staged.write_tree_to(repo)
    } else {
        index.write_tree_to(repo)
    };
    // libgit2 answers the tree the index remembers without a look at it
    match tree.and_then(|tree| repo.find_tree(tree).map(|tree| tree.id())) {
        Ok(tree) => Ok(tree),
        Err(e) if matches!(e.class(), git2::ErrorClass::Tree | git2::ErrorClass::Odb) => {
            Err(failed(
                "write the index's tree",
                &format!(
                    "the index names what this repository does not have ({}): git was run in another repository with \
                     this one's index, by a hook that must unset GIT_INDEX_FILE first. specforge git reset puts back an \
                     index left like that",
                    e.message()
                ),
            ))
        }
        Err(e) => Err(at(e)),
    }
}

/// The index of `repo` as a tree.
pub(crate) fn index_tree(repo: &git2::Repository) -> Result<git2::Oid, GitError> {
    let mut index = repo.index().map_err(|e| failed("read the index", &e))?;
    written_tree(repo, &mut index)
}

/// Record `tree` as a commit on `head`, whose parents are `parents`, written by `author`, `action` in the reflog.
#[expect(
    clippy::too_many_arguments,
    reason = "what a commit is made of; a struct would only rename them"
)]
pub(crate) fn record(
    gix_port: &Gix,
    place: &GitPlace,
    tree: git2::Oid,
    head: HeldHead<'_>,
    message: &str,
    parents: Vec<Sha>,
    allow_empty: bool,
    author: &Author,
    action: &str,
) -> Result<Committed, GitError> {
    let tree = gix::ObjectId::from_hex(tree.to_string().as_bytes())
        .map_err(|e| failed("read the index's tree", &e))?;
    let repo = gix_owned(place)?;
    let parents: Vec<gix::ObjectId> = parents.iter().map(id).collect::<Result<_, _>>()?;
    let parent = parents.first().copied();
    let parent_tree = match parent {
        Some(parent) => repo
            .find_commit(parent)
            .map_err(|e| failed("read HEAD", &e))?
            .tree_id()
            .map_err(|e| failed("read HEAD's tree", &e))?
            .detach(),
        None => repo.empty_tree().id,
    };
    if !allow_empty && parent_tree == tree {
        return Err(nothing());
    }
    let branch = repo
        .head_name()
        .map_err(|e| failed("read HEAD", &e))?
        .map(|name| name.shorten().to_string());
    let committer = repo
        .committer()
        .ok_or_else(nobody)?
        .map_err(|e| failed("read the committer", &e))?;
    let author = gix::actor::SignatureRef {
        name: author.name.as_str().into(),
        email: author.email.as_str().into(),
        time: &author.time,
    };
    let commit = gix::objs::Commit {
        message: message.into(),
        tree,
        author: author.into(),
        committer: committer.into(),
        encoding: None,
        parents: parents.iter().copied().collect(),
        extra_headers: Vec::new(),
    };
    let sha = stored(place, &commit, "record the commit")?;
    let said = match action.starts_with("merge ") {
        true => "Merge made by specforge.",
        false => message.lines().next().unwrap_or_default(),
    };
    head.move_to(&sha, &format!("{action}: {said}"))?;
    let files = match &parent {
        Some(parent) => gix_port
            .diff(
                place,
                &DiffQuery {
                    base: Some(Sha::new(parent.to_string())),
                    head: DiffSide::Commit(sha.clone()),
                    paths: Vec::new(),
                    patch: false,
                    hunks: false,
                    renames: true,
                    budget: None,
                },
            )?
            .into_iter()
            .map(|file| file.path)
            .collect(),
        None => gix_port
            .tree(place, &sha, Path::new(""))?
            .into_iter()
            .map(|(path, _)| path.to_string_lossy().replace('\\', "/"))
            .collect(),
    };
    Ok(Committed {
        sha,
        branch,
        parents: parents.iter().map(|p| Sha::new(p.to_string())).collect(),
        files,
    })
}
