//! The `Git` port's merge, reset, restore, stash, cherry-pick and revert (ADR 0339 D5). libgit2 works out what a merge
//! makes, without a file; [`crate::files`] writes it, and what git leaves beside it is written here. A commit the
//! operation makes is recorded as `git commit` records one.

use specforge_effects::git::{
    GitConflict, GitError, GitPlace, GitStash, Merged, Merging, ResetMode, Restoring, Sha,
};

use crate::files::{
    Files, Labels, entries, head_commit, stash_popped, stash_pushed, stashed, tree_in, tree_of,
};
use crate::head::{HeldHead, head_of, moving_from, oid, resetting};
use crate::held::{makeable, under};
use crate::letters::{author, shown, taken, told, who};
use crate::shared::shared;
use crate::write::{
    author_of, conclude, configured_author, index_tree, libgit2, libgit2_read, record, written_tree,
};
use crate::{Gix, failed};

/// What git leaves in the repository beside the index and the files, for the commit that concludes the operation.
fn left(place: &GitPlace, name: &str, text: &str) -> Result<(), GitError> {
    std::fs::write(place.git_dir.join(name), text).map_err(|e| failed(&format!("write {name}"), &e))
}

/// `message` for that commit, and the files in conflict as git lists them, in comments.
fn message_left(
    place: &GitPlace,
    message: &str,
    conflicts: &[GitConflict],
) -> Result<(), GitError> {
    let mut text = message.to_string();
    if !conflicts.is_empty() {
        text.push_str("\n# Conflicts:\n");
    }
    for conflict in conflicts {
        text.push_str(&format!("#\t{}\n", conflict.path));
    }
    left(place, "MERGE_MSG", &text)
}

/// The message left for that commit, `given` written there first.
pub(crate) fn message(place: &GitPlace, given: Option<&str>) -> Result<String, GitError> {
    crate::write::owned(place)?;
    if let Some(given) = given {
        left(place, "MERGE_MSG", given)?;
    }
    let text = std::fs::read(place.git_dir.join("MERGE_MSG"));
    let text = text.map_err(|e| failed("read MERGE_MSG", &e))?;
    crate::letters::own(&crate::open(place)?, &text, "MERGE_MSG")
}

/// Refused as git refuses what makes a commit of its own: another operation waits for its commit, or something is
/// staged, which this commit would take.
fn unbusy(repo: &git2::Repository, what: &str) -> Result<(), GitError> {
    if repo.state() != git2::RepositoryState::Clean {
        return Err(failed(
            what,
            &"a merge, a cherry-pick or a revert is in progress: conclude or abort it first",
        ));
    }
    let mut index = repo.index().map_err(|e| failed("read the index", &e))?;
    crate::write::settled(repo)?;
    let head = (head_commit(repo)?).map(|head| head.tree_id());
    match head == Some(written_tree(repo, &mut index)?) || head.is_none() {
        true => Ok(()),
        false => Err(failed(
            what,
            &"changes are staged, which its commit would take: commit them or stash them first",
        )),
    }
}

/// The index's conflicts, by path, as `git status` names each.
fn conflicts(repo: &git2::Repository) -> Result<Vec<GitConflict>, GitError> {
    let index = repo.index().map_err(|e| failed("read the index", &e))?;
    let mut out = Vec::new();
    for conflict in index
        .conflicts()
        .map_err(|e| failed("read the index", &e))?
    {
        let conflict = conflict.map_err(|e| failed("read the index", &e))?;
        let path = [&conflict.our, &conflict.their, &conflict.ancestor]
            .into_iter()
            .flatten()
            .next()
            .map(|entry| String::from_utf8_lossy(&entry.path).into_owned())
            .unwrap_or_default();
        let kind = match (&conflict.ancestor, &conflict.our, &conflict.their) {
            (None, Some(_), Some(_)) => "both_added",
            (Some(_), None, Some(_)) => "deleted_by_us",
            (Some(_), Some(_), None) => "deleted_by_them",
            (None, Some(_), None) => "added_by_us",
            (None, None, Some(_)) => "added_by_them",
            (Some(_), None, None) => "both_deleted",
            _ => "both_modified",
        };
        out.push(GitConflict {
            path,
            kind: kind.to_string(),
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

pub(crate) fn merge(
    port: &Gix,
    place: &GitPlace,
    theirs: &Sha,
    merging: &Merging,
) -> Result<Merged, GitError> {
    // asked before anything is held: git holds nothing to find that there is nothing to merge
    let repo = libgit2(place)?;
    let analysis = analyzed(&repo, theirs)?;
    if analysis.is_up_to_date() {
        let head = head_of(&repo);
        let _shared = shared(place)?;
        moving_from(place, head.as_ref())?;
        return Ok(Merged {
            sha: head,
            fast_forward: false,
            conflicts: Vec::new(),
        });
    }
    under(place, "merge", |repo| {
        merged(port, place, repo, theirs, merging)
    })
}

fn analyzed(repo: &git2::Repository, theirs: &Sha) -> Result<git2::MergeAnalysis, GitError> {
    let annotated = repo
        .find_annotated_commit(oid(theirs)?)
        .map_err(|e| failed("read the commit to merge", &e))?;
    let (analysis, _) = repo
        .merge_analysis(&[&annotated])
        .map_err(|e| failed("compare the histories", &e))?;
    Ok(analysis)
}

fn merged(
    port: &Gix,
    place: &GitPlace,
    repo: &git2::Repository,
    theirs: &Sha,
    merging: &Merging,
) -> Result<Merged, GitError> {
    let fast_forward = merging.fast_forward;
    let heads = libgit2_read(place)?;
    // one left staged moves no ref
    let head = match merging.squash || merging.no_commit {
        true => None,
        false => Some(HeldHead::of(&heads, place, "merge")?),
    };
    let analysis = analyzed(repo, theirs)?;
    if analysis.is_fast_forward() && fast_forward != Some(false) && !merging.squash {
        let target = repo
            .find_commit(oid(theirs)?)
            .map_err(|e| failed("read the commit to merge", &e))?;
        // --no-commit takes a fast-forward too, as git does
        let head = match head {
            Some(head) => head,
            None => HeldHead::of(&heads, place, "merge")?,
        };
        let from = entries(&tree_of(head_commit(repo)?.as_ref())?);
        moving_from(place, head.at.as_ref())?;
        Files::of(repo, place, "merge")?.forward(&from, &mut tree_of(Some(&target))?, None)?;
        head.move_to(theirs, &format!("merge {}: Fast-forward", merging.name))?;
        return Ok(Merged {
            sha: Some(theirs.clone()),
            fast_forward: true,
            conflicts: Vec::new(),
        });
    }
    if fast_forward == Some(true) && !analysis.is_fast_forward() {
        return Err(GitError(
            "the histories have diverged: no fast-forward is possible".into(),
        ));
    }
    let Some(ours) = head_of(repo) else {
        return Err(GitError("HEAD has no commit to merge into".into()));
    };
    unbusy(repo, "merge")?;
    // asked before the first change, as all that can refuse the commit is
    let me = head
        .as_ref()
        .map(|_| configured_author(place))
        .transpose()?;
    let read = |e: git2::Error| failed("read the commits to merge", &e);
    let (from, to) = (
        repo.find_commit(oid(&ours)?).map_err(read)?,
        repo.find_commit(oid(theirs)?).map_err(read)?,
    );
    let mut merged = repo
        .merge_commits(&from, &to, None)
        .map_err(|e| failed("merge", &e))?;
    // none for two histories that share nothing
    let before = (repo.merge_base(from.id(), to.id()))
        .and_then(|base| repo.find_commit(base))
        .ok();
    let labels = Labels {
        base: "merged common ancestors".into(),
        ours: "HEAD".into(),
        theirs: merging.name.clone(),
        other: entries(&tree_of(Some(&to))?),
        before: entries(&tree_of(before.as_ref())?),
    };
    let from = entries(&tree_of(Some(&from))?);
    moving_from(place, Some(&ours))?;
    Files::of(repo, place, "merge")?.forward(&from, &mut merged, Some(&labels))?;
    let conflicts = conflicts(repo)?;
    if merging.squash {
        squashed(place, repo, &ours, theirs)?;
    } else {
        left(place, "MERGE_HEAD", &format!("{}\n", theirs.as_str()))?;
        message_left(place, &merging.message, &conflicts)?;
        let mode = match fast_forward {
            Some(false) => "no-ff",
            _ => "",
        };
        left(place, "MERGE_MODE", mode)?;
    }
    let (head, me) = match (head, me) {
        (Some(head), Some(me)) if conflicts.is_empty() => (head, me),
        // left as git leaves it: staged for the commit that records it, or in progress for the user to resolve
        _ => {
            return Ok(Merged {
                sha: None,
                fast_forward: false,
                conflicts,
            });
        }
    };
    let committed = record(
        port,
        place,
        index_tree(repo)?,
        head,
        &merging.message,
        vec![ours, theirs.clone()],
        true,
        &me,
        &format!("merge {}", merging.name),
    )?;
    conclude(place)?;
    Ok(Merged {
        sha: Some(committed.sha),
        fast_forward: false,
        conflicts: Vec::new(),
    })
}

/// `SQUASH_MSG`, which git leaves a squash alone, naming each commit it brings, newest first.
fn squashed(
    place: &GitPlace,
    repo: &git2::Repository,
    ours: &Sha,
    theirs: &Sha,
) -> Result<(), GitError> {
    let at = |e: git2::Error| failed("list the squashed commits", &e);
    let mut walk = repo.revwalk().map_err(at)?;
    walk.push(oid(theirs)?).map_err(at)?;
    walk.hide(oid(ours)?).map_err(at)?;
    let mut message = String::from("Squashed commit of the following:\n");
    for commit in walk {
        let commit = repo.find_commit(commit.map_err(at)?).map_err(at)?;
        let line = told(&commit, author(&commit));
        let (name, address) = who(&line);
        message.push_str(&format!(
            "\ncommit {}\nAuthor: {name} <{address}>\n\n",
            commit.id()
        ));
        for line in told(&commit, commit.message_bytes()).lines() {
            message.push_str(&format!("    {line}\n"));
        }
    }
    left(place, "SQUASH_MSG", &message)
}

/// `HEAD`'s branch on `to`, and the index, and with `hard` the files. libgit2's own `reset` moves the branch itself, and
/// would find the lock this holds from before the first change.
pub(crate) fn reset(
    place: &GitPlace,
    to: &Sha,
    named: &str,
    mode: ResetMode,
) -> Result<(), GitError> {
    let log = resetting(named);
    if mode == ResetMode::Soft {
        // as git: "Cannot do a soft reset in the middle of a merge"
        if place.git_dir.join("MERGE_HEAD").exists() {
            return Err(GitError(
                "a merge is in progress: a soft reset would keep its index, so conclude or abort it first".into(),
            ));
        }
        let heads = libgit2(place)?;
        let head = HeldHead::of(&heads, place, "reset")?;
        moving_from(place, head.at.as_ref())?;
        return head.move_to(to, &log);
    }
    under(place, "reset", |repo| {
        let heads = libgit2_read(place)?;
        let head = HeldHead::of(&heads, place, "reset")?;
        let target = repo
            .find_object(oid(to)?, None)
            .and_then(|object| object.peel_to_commit())
            .map_err(|e| failed("read the commit to reset to", &e))?;
        let goal = entries(&tree_of(Some(&target))?);
        let files = Files::of(repo, place, "reset")?;
        match mode {
            ResetMode::Hard => files.back(&goal, true)?,
            _ => files.unstaged(&goal)?,
        }
        moving_from(place, head.at.as_ref())?;
        head.move_to(to, &log)?;
        conclude(place)
    })
}

pub(crate) fn restore(
    place: &GitPlace,
    paths: &[String],
    restoring: &Restoring,
) -> Result<(), GitError> {
    under(place, "restore the files", |repo| {
        let source = match &restoring.source {
            Some(sha) => Some(
                repo.find_object(oid(sha)?, None)
                    .and_then(|object| object.peel_to_commit())
                    .map_err(|e| failed("read the commit to restore from", &e))?,
            ),
            None if restoring.staged => head_commit(repo)?,
            None => None,
        };
        if source.is_none() && restoring.staged {
            return Err(GitError(
                "HEAD has no commit to restore from: take the files out of the index with specforge git rm --cached"
                    .into(),
            ));
        }
        let source = match &source {
            Some(source) => Some(entries(&tree_of(Some(source))?)),
            None => None,
        };
        Files::of(repo, place, "restore the files")?.restored(paths, source.as_ref(), restoring)
    })
}

pub(crate) fn stash_push(
    place: &GitPlace,
    message: Option<&str>,
    untracked: bool,
) -> Result<Option<Sha>, GitError> {
    under(place, "stash the changes", |repo| {
        let heads = libgit2_read(place)?;
        stash_pushed(repo, place, message, untracked, || {
            // git ends with a reset, which moves `HEAD` to where it is: held here, so that it refuses first
            let head = HeldHead::of(&heads, place, "stash the changes")?;
            // libgit2 makes the stash's reflog before it takes this
            makeable(
                "stash the changes",
                &place.common_dir.join("refs/stash.lock"),
            )?;
            Ok(head)
        })
    })
}

pub(crate) fn stash_pop(place: &GitPlace, index: usize) -> Result<(), GitError> {
    let what = format!("apply stash@{{{index}}}");
    under(place, &what, |repo| {
        // libgit2 takes this to drop the stash, once its files are there
        makeable(&what, &place.common_dir.join("refs/stash.lock"))?;
        stash_popped(repo, place, index)?;
        // libgit2 leaves the last stash's reflog, empty
        if repo.find_reference("refs/stash").is_err() {
            let _ = std::fs::remove_file(place.common_dir.join("logs/refs/stash"));
        }
        Ok(())
    })
}

pub(crate) fn stashes(place: &GitPlace) -> Result<Vec<GitStash>, GitError> {
    let stashed = stashed(&libgit2_read(place)?).map_err(|e| failed("list the stashes", &e))?;
    let stash = |(index, (oid, message)): (usize, (git2::Oid, Vec<u8>))| GitStash {
        index,
        message: shown(&message, None).into_owned(),
        sha: Sha::new(oid.to_string()),
    };
    Ok(stashed.into_iter().enumerate().map(stash).collect())
}

/// Apply `commit` onto `HEAD` (or its inverse, `revert`), and with `record` record it when nothing conflicts: a
/// cherry-pick keeps the commit's author and message, a revert says what it reverts.
pub(crate) fn pick(
    port: &Gix,
    place: &GitPlace,
    commit: &Sha,
    revert: bool,
    record: bool,
) -> Result<Merged, GitError> {
    let what = if revert { "revert" } else { "cherry-pick" };
    under(place, what, |repo| {
        picked_onto(port, place, repo, commit, revert, record)
    })
}

fn picked_onto(
    port: &Gix,
    place: &GitPlace,
    repo: &git2::Repository,
    commit: &Sha,
    revert: bool,
    recorded: bool,
) -> Result<Merged, GitError> {
    let what = if revert { "revert" } else { "cherry-pick" };
    let heads = libgit2_read(place)?;
    let head = HeldHead::of(&heads, place, what)?;
    let Some(onto) = head.at.clone() else {
        return Err(GitError("HEAD has no commit to apply onto".into()));
    };
    unbusy(repo, what)?;
    let picked = repo
        .find_commit(oid(commit)?)
        .map_err(|e| failed("read the commit", &e))?;
    // what the new commit takes is read before the first change
    let me = configured_author(place)?;
    let author = match revert {
        true => me,
        false => author_of(&picked)?,
    };
    let original = taken(&picked, picked.message_bytes())?;
    let (message, conflicts) = applied(place, repo, &picked, revert, original)?;
    let (what, name) = match revert {
        true => ("revert", "REVERT_HEAD"),
        false => ("cherry-pick", "CHERRY_PICK_HEAD"),
    };
    // as git: a revert that conflicts with nothing is not in progress while its hooks run
    if recorded || !revert || !conflicts.is_empty() {
        left(place, name, &format!("{}\n", commit.as_str()))?;
    }
    if !recorded || !conflicts.is_empty() {
        return Ok(Merged {
            sha: None,
            fast_forward: false,
            conflicts,
        });
    }
    let committed = record(
        port,
        place,
        index_tree(repo)?,
        head,
        &message,
        vec![onto],
        false,
        &author,
        what,
    )?;
    conclude(place)?;
    Ok(Merged {
        sha: Some(committed.sha),
        fast_forward: false,
        conflicts: Vec::new(),
    })
}

/// The message git gives a revert of the commit `original` is the message of.
fn reverting(original: &str, commit: &Sha) -> String {
    let subject = original.lines().next().unwrap_or_default();
    format!(
        "Revert \"{subject}\"\n\nThis reverts commit {commit}.\n",
        commit = commit.as_str()
    )
}

/// Apply `commit` (or its inverse, `revert`) onto the index as it stands and leave it staged, the files with it
/// (`git cherry-pick -n`, `git revert -n`): a three-way merge of trees, so a second one stacks on the first. As git,
/// a revert leaves `REVERT_HEAD` and a cherry-pick no `CHERRY_PICK_HEAD`; both leave the message in `MERGE_MSG`.
pub(crate) fn pick_staged(
    place: &GitPlace,
    commit: &Sha,
    revert: bool,
) -> Result<Merged, GitError> {
    let what = if revert { "revert" } else { "cherry-pick" };
    under(place, what, |repo| {
        let picked = repo
            .find_commit(oid(commit)?)
            .map_err(|e| failed("read the commit", &e))?;
        crate::write::settled(repo)?;
        // a draft for the person who commits it
        let original = told(&picked, picked.message_bytes());
        let (_, conflicts) = applied(place, repo, &picked, revert, original)?;
        if revert {
            left(place, "REVERT_HEAD", &format!("{}\n", commit.as_str()))?;
        }
        Ok(Merged {
            sha: None,
            fast_forward: false,
            conflicts,
        })
    })
}

/// `picked`, whose message is `original`, or its inverse, onto the index and the files: the message git gives its commit,
/// left in `MERGE_MSG`, and what conflicts.
fn applied(
    place: &GitPlace,
    repo: &git2::Repository,
    picked: &git2::Commit<'_>,
    revert: bool,
    original: String,
) -> Result<(String, Vec<GitConflict>), GitError> {
    let what = if revert { "revert" } else { "cherry-pick" };
    let commit = Sha::new(picked.id().to_string());
    let read = |e: git2::Error| failed("read the commit", &e);
    if picked.parent_count() > 1 {
        return Err(GitError(format!(
            "{} is a merge: git needs -m to say which parent it undoes or applies, which specforge does not take",
            commit.short()
        )));
    }
    let parent = match picked.parent(0) {
        Ok(parent) => parent.tree().map_err(read)?,
        // a root commit: against the empty tree, as git takes it
        Err(_) => {
            let empty = repo
                .treebuilder(None)
                .and_then(|builder| builder.write())
                .map_err(|e| failed("write the empty tree", &e))?;
            repo.find_tree(empty).map_err(read)?
        }
    };
    let mut index = repo.index().map_err(|e| failed("read the index", &e))?;
    let ours = written_tree(repo, &mut index)?;
    let ours = repo.find_tree(ours).map_err(read)?;
    let own = picked.tree().map_err(read)?;
    let (base_tree, theirs_tree) = if revert {
        (&own, &parent)
    } else {
        (&parent, &own)
    };
    let mut merged = repo
        .merge_trees(base_tree, &ours, theirs_tree, None)
        .map_err(|e| failed(what, &e))?;
    let short = (picked.as_object().short_id()).map_err(read)?;
    let named = format!(
        "{} ({})",
        String::from_utf8_lossy(&short),
        original.lines().next().unwrap_or_default()
    );
    let before = format!("parent of {named}");
    let (base, theirs) = if revert {
        (named, before)
    } else {
        (before, named)
    };
    let labels = Labels {
        base,
        ours: "HEAD".into(),
        theirs,
        other: entries(&tree_in(theirs_tree)?),
        before: entries(&tree_in(base_tree)?),
    };
    let from = tree_in(&ours)?;
    drop(index);
    Files::of(repo, place, what)?.forward(&entries(&from), &mut merged, Some(&labels))?;
    let conflicts = conflicts(repo)?;
    let message = if revert {
        reverting(&original, &commit)
    } else {
        original
    };
    message_left(place, &message, &conflicts)?;
    Ok((message, conflicts))
}

/// End the cherry-pick or revert in progress (`--quit`), and with `abort` put back as `HEAD` has them the paths
/// the index changed or holds conflicted, as git's `reset --merge` does, other files' changes kept (`--abort`).
pub(crate) fn pick_end(place: &GitPlace, abort: bool) -> Result<bool, GitError> {
    let sequencer = place.git_dir.join("sequencer");
    let sequenced = std::fs::symlink_metadata(&sequencer).is_ok();
    // a sequencer is what --quit ends, so it alone does not refuse the write; a rebase or a bisect still does
    if sequenced && crate::write::foreign_operation(place) == Some(crate::write::SEQUENCER) {
        crate::write::owned(place)?;
    } else {
        crate::write::writable(place)?;
    }
    let in_progress = sequenced
        || ["CHERRY_PICK_HEAD", "REVERT_HEAD"]
            .iter()
            .any(|name| place.git_dir.join(name).exists());
    if abort {
        if !in_progress {
            return Err(GitError("no cherry-pick or revert is in progress".into()));
        }
        if sequenced {
            return Err(GitError(
                "a sequence of picks git started is in progress: specforge aborts a single cherry-pick or revert: \
                 end it with specforge git cherry-pick --quit (specforge git revert --quit), then put HEAD's files \
                 back with specforge git reset --hard HEAD"
                    .into(),
            ));
        }
        under(place, "abort", |repo| {
            // git's is a reset, which moves `HEAD` to where it is
            let heads = libgit2_read(place)?;
            let held = HeldHead::of(&heads, place, "abort")?;
            let head = entries(&tree_of(head_commit(repo)?.as_ref())?);
            Files::of(repo, place, "abort")?.back(&head, false)?;
            held.stays(None)
        })?;
    }
    if sequenced {
        // a link is removed itself, never followed
        let gone = match std::fs::symlink_metadata(&sequencer) {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&sequencer),
            _ => std::fs::remove_file(&sequencer),
        };
        gone.map_err(|e| failed("remove the sequencer's state", &e))?;
    }
    conclude(place)?;
    Ok(in_progress)
}
