//! The repository's own hooks (ADR 0339 D5): found where git finds them, run through the Process port in the order and
//! with the arguments and variables git gives them, and what they leave of a commit's message and index taken as git takes
//! it. `specforge git hook run` runs one alone.

use std::path::{Path, PathBuf};

use serde::Serialize;
use specforge_common::remedy::{command, printable};
use specforge_effects::git::{
    Author, Committed, GitPlace, HandedMessage, HeldIndex, Planned, Recording, Sha,
};
use specforge_effects::process::{OUTPUT_CAP, USER_CEILING};
use specforge_effects::{
    Ceiling, EffectRequest, EnvVar, Output, ProcessClass, ProcessRequest, Shown,
};

use super::super::{Verbs, slashed};
use super::commit::{cleaned, empty_message, write_failed};
use crate::{OpError, OpErrorKind};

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
    let ran = Hooks::of(verbs, &place)?.run(name, &Told::default(), args)?;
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

/// What a hook is told beyond its arguments.
#[derive(Clone, Copy, Default)]
pub(super) struct Told<'a> {
    /// The index it reads and stages into, by the name git gives it; none leaves the hook to find the repository's.
    pub(super) index: Option<&'a Path>,
    /// Who writes the commit: git names it to the hooks of `git commit` alone.
    pub(super) author: Option<&'a Author>,
    /// What the reflog says of a merge.
    pub(super) reflog: Option<&'a str>,
    /// What a refusal of the hook stops, and what to do then.
    pub(super) stops: Option<Stops>,
    /// The top of the worktree the verb ran in, for a hook that runs in one it just added, which git leaves it to find.
    added_from: Option<&'a Path>,
}

/// What a hook that refuses stops.
#[derive(Clone, Copy)]
pub(super) enum Stops {
    /// `git commit`: nothing has happened.
    Commit,
    /// A merge, a cherry-pick or a revert, applied and not recorded.
    Applied(&'static str),
    /// Nothing: the files are checked out.
    Checkout,
}

impl Stops {
    fn said(self) -> &'static str {
        match self {
            Stops::Commit => ": nothing was committed",
            Stops::Applied(_) => ": it is applied and staged, and not committed",
            Stops::Checkout => ": the files are checked out",
        }
    }

    fn advice(self, name: &str) -> String {
        match self {
            Stops::Commit if name == "prepare-commit-msg" => format!(
                "fix what the {name} hook reports: git runs it even when no hook is to run, and so does specforge"
            ),
            Stops::Commit => format!(
                "fix what the {name} hook reports, or run specforge git commit --no-verify to commit without the \
                 repository's hooks"
            ),
            Stops::Applied(what) => format!(
                "fix what the {name} hook reports and record the {what} with specforge git commit, or drop it with \
                 specforge git reset --hard HEAD"
            ),
            Stops::Checkout => format!(
                "fix what the {name} hook reports and run it again with {}: the verb did its work, and fails as git's \
                 does",
                command("specforge git hook run {}", &[name])
            ),
        }
    }
}

/// The repository's hooks, where git finds them.
pub(super) struct Hooks<'v> {
    pub(super) verbs: &'v Verbs,
    pub(super) place: &'v GitPlace,
    dir: PathBuf,
}

impl<'v> Hooks<'v> {
    /// `core.hooksPath` as git interpolates it (`~/`, `~user/`), from the top when relative, else the common
    /// directory's `hooks`. Set to nothing it is the root of the file system, which holds no hook: how a person turns
    /// them off.
    pub(super) fn of(verbs: &'v Verbs, place: &'v GitPlace) -> Result<Self, OpError> {
        let configured = verbs
            .ports()
            .git
            .config_path(place, "core.hooksPath")
            .map_err(write_failed)?;
        let dir = match configured {
            Some(path) if path.as_os_str().is_empty() => PathBuf::from("/"),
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

    /// Whether git would run one of `names`.
    pub(super) fn any(&self, names: &[&str]) -> bool {
        names.iter().any(|name| self.find(name).is_some())
    }

    /// Refused where the project lets no program run and git would run one of `names`: asked before a verb changes
    /// anything, when its hook runs after it.
    pub(super) fn may(&self, names: &[&str]) -> Result<(), OpError> {
        for hook in names.iter().filter_map(|name| self.find(name)) {
            self.verbs.permit(&EffectRequest::Process(ProcessRequest {
                argv: vec![slashed(&hook)],
                ..ProcessRequest::default()
            }))?;
        }
        Ok(())
    }

    /// The variables git gives a hook. Its own programs' folder is not among them: specforge runs none.
    fn env(&self, told: &Told<'_>) -> Vec<EnvVar> {
        let top = told.added_from.unwrap_or(&self.place.toplevel);
        let from_top = self.verbs.cwd().strip_prefix(top);
        let prefix = match from_top.map(slashed) {
            Ok(rel) if !rel.is_empty() => format!("{rel}/"),
            _ => String::new(),
        };
        let mut env = vec![("GIT_PREFIX", prefix)];
        if let Some(index) = told.index {
            // no hook may open an editor
            env.push(("GIT_EDITOR", ":".into()));
            env.push(("GIT_INDEX_FILE", index.to_string_lossy().into_owned()));
        }
        if let Some(git_dir) = self
            .place
            .git_dir_told()
            .filter(|_| told.added_from.is_none())
        {
            env.push(("GIT_DIR", git_dir.to_string_lossy().into_owned()));
        }
        if let Some(author) = told.author {
            env.push(("GIT_AUTHOR_NAME", author.name.clone()));
            env.push(("GIT_AUTHOR_EMAIL", author.email.clone()));
            env.push(("GIT_AUTHOR_DATE", format!("@{}", author.time)));
        }
        if let Some(reflog) = told.reflog {
            env.push(("GIT_REFLOG_ACTION", reflog.into()));
        }
        env.into_iter()
            .map(|(name, value)| EnvVar {
                name: name.to_string(),
                value: Some(value),
            })
            .collect()
    }

    /// Run the hook `name` with `args` in the working tree's top, when it is there: whether it was. Its output goes to
    /// stderr, so stdout keeps the answer. A hook that fails refuses; one that cannot run refuses too (fail closed), and
    /// both say what to do.
    pub(super) fn run(
        &self,
        name: &str,
        told: &Told<'_>,
        args: &[String],
    ) -> Result<bool, OpError> {
        let Some(hook) = self.find(name) else {
            return Ok(false);
        };
        let advice = |error: OpError| match told.stops {
            Some(stops) => error.with_suggestion(stops.advice(name)),
            None => error,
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
            env: self.env(told),
            stdin: Some(Vec::new()),
            deadline_ms: u64::try_from(USER_CEILING.as_millis()).unwrap_or(u64::MAX),
            output_cap: OUTPUT_CAP,
            ..ProcessRequest::default()
        };
        let shown = printable(&hook.to_string_lossy()).to_string();
        self.verbs
            .permit(&EffectRequest::Process(request.clone()))
            .map_err(advice)?;
        let stands = told.stops.map_or("", Stops::said);
        let outcome = self.verbs.ports().process.run_within(
            &request,
            &self.place.toplevel,
            Output::Tee {
                capture: &mut std::io::sink(),
                shown: Shown::Stderr,
            },
            Ceiling::User,
        );
        match outcome.class {
            ProcessClass::Exited(0) => Ok(true),
            ProcessClass::NotFound | ProcessClass::CannotStart(_) | ProcessClass::NoDirectory => {
                Err(advice(OpError::new(
                    OpErrorKind::PreconditionFailed,
                    super::HOOK_CANNOT_RUN,
                    format!("the {name} hook {shown} {}{stands}", outcome.class),
                )))
            }
            class => Err(advice(OpError::new(
                OpErrorKind::PreconditionFailed,
                super::HOOK_REFUSED,
                format!("the {name} hook {shown} {class}{stands}"),
            ))),
        }
    }
}

impl Hooks<'_> {
    pub(super) fn head(&self) -> Result<Option<Sha>, OpError> {
        let git = &self.verbs.ports().git;
        git.commit(self.place, "HEAD").map_err(super::failed)
    }

    fn hold(&self) -> Result<Box<dyn HeldIndex + '_>, OpError> {
        let git = &self.verbs.ports().git;
        git.hold_index(self.place).map_err(write_failed)
    }

    /// The hook `name` over the message `handed`, and the message as it leaves it. git's own file, which every commit
    /// writes, is read where `HEAD` is still the one the commit was planned on.
    fn edited(
        &self,
        name: &str,
        told: &Told<'_>,
        handed: &mut HandedMessage,
        source: &[&str],
        planned: &Planned,
    ) -> Result<String, OpError> {
        let mut args = vec![handed.file().to_string_lossy().into_owned()];
        args.extend(source.iter().map(|word| word.to_string()));
        self.run(name, told, &args)?;
        let alone = self.head()?.as_ref() == planned.parents.first();
        Ok(handed.taken(alone).map_err(write_failed)?.to_string())
    }

    /// `post-commit`: the commit is made, whatever it answers.
    fn after(&self, author: Option<&Author>) {
        let index = self.place.index_told();
        let told = Told {
            index: Some(&index),
            author,
            ..Told::default()
        };
        let _ = self.run("post-commit", &told, &[]);
    }

    /// `post-merge` of a merge that is over, which left one change staged when `squash`: its answer changes nothing.
    pub(super) fn after_merge(&self, squash: bool, reflog: &str) {
        let told = Told {
            reflog: Some(reflog),
            ..Told::default()
        };
        let squash = if squash { "1" } else { "0" };
        let _ = self.run("post-merge", &told, &[squash.to_string()]);
    }

    /// `post-checkout` of the files a verb checked out: `from`, the commit they were at, and whether it moved to a branch
    /// or restored files of one; `added_from`, the worktree the verb ran in where it added this one. As git, the verb is
    /// done and fails with the hook.
    pub(super) fn after_checkout(
        &self,
        from: Option<&Sha>,
        branch: bool,
        added_from: Option<&Path>,
    ) -> Result<(), OpError> {
        let told = Told {
            stops: Some(Stops::Checkout),
            added_from,
            ..Told::default()
        };
        let named = |sha: Option<&Sha>| match sha {
            Some(sha) => sha.as_str().to_string(),
            None => "0".repeat(40),
        };
        let branch = if branch { "1" } else { "0" };
        let args = [named(from), named(self.head()?.as_ref()), branch.into()];
        self.run("post-checkout", &told, &args).map(drop)
    }

    /// The merge that is applied and staged, recorded. As git: its files are settled before `pre-merge-commit`, and
    /// `prepare-commit-msg` and `commit-msg` are handed git's `MERGE_MSG`, which only one merge of a worktree has.
    /// A message `given` with the merge is there without its last line's end.
    pub(super) fn record_merge(
        &self,
        reflog: &str,
        given: Option<&str>,
    ) -> Result<Committed, OpError> {
        let mut planned = (self.hold()?)
            .planned(&Recording::default())
            .map_err(write_failed)?;
        planned.action = reflog.into();
        let index = self.place.index_told();
        let told = Told {
            index: Some(&index),
            reflog: Some(reflog),
            stops: Some(Stops::Applied("merge")),
            ..Told::default()
        };
        self.run("pre-merge-commit", &told, &[])?;
        let file = self.place.git_dir.join("MERGE_MSG");
        let git = &self.verbs.ports().git;
        git.merge_message(self.place, given.map(str::trim_end))
            .map_err(write_failed)?;
        let named = file.to_string_lossy().into_owned();
        self.run(
            "prepare-commit-msg",
            &told,
            &[named.clone(), "merge".into()],
        )?;
        self.run("commit-msg", &told, &[named])?;
        let left = git.merge_message(self.place, None).map_err(write_failed)?;
        let message = cleaned(&left).ok_or_else(empty_message)?;
        (self.hold()?)
            .commit(&message, &planned)
            .map_err(write_failed)
    }

    /// The cherry-pick or the revert (`what`) that is applied and staged, recorded. As git: `prepare-commit-msg` alone
    /// runs before it, and its message is kept as that leaves it.
    pub(super) fn record_pick(&self, what: &'static str) -> Result<Committed, OpError> {
        let git = &self.verbs.ports().git;
        let mut planned = (self.hold()?)
            .planned(&Recording::default())
            .map_err(write_failed)?;
        planned.unfinished = what == "cherry-pick";
        planned.action = what.into();
        let index = self.place.index_told();
        let told = Told {
            index: Some(&index),
            stops: Some(Stops::Applied(what)),
            ..Told::default()
        };
        let mut message = git.merge_message(self.place, None).map_err(write_failed)?;
        let mut handed = git
            .hand_message(self.place, &message)
            .map_err(write_failed)?;
        if !planned.nothing {
            message = self.edited(
                "prepare-commit-msg",
                &told,
                &mut handed,
                &["message"],
                &planned,
            )?;
        }
        if message.trim().is_empty() {
            return Err(empty_message());
        }
        let committed = (self.hold()?)
            .commit(&message, &planned)
            .map_err(write_failed)?;
        drop(handed);
        self.after(None);
        if planned.unfinished {
            git.pick_end(self.place, false).map_err(write_failed)?;
        }
        Ok(committed)
    }
}

/// One `git commit`, from the index it holds to its `post-commit`.
pub(super) struct Commit<'a> {
    pub(super) hooks: &'a Hooks<'a>,
    /// The commit staged something itself: as git, the lock keeps that until it is recorded, and its hooks stage into it.
    /// A commit of the index as it stands lets the lock go while they run, so that one can stage a file with git.
    pub(super) kept: bool,
    pub(super) verify: bool,
    /// Where the message comes from, as git tells `prepare-commit-msg`.
    pub(super) source: Vec<&'a str>,
}

impl<'a> Commit<'a> {
    /// As git: `pre-commit` may stage into the commit; then what it records is settled, and `prepare-commit-msg` (even
    /// without `verify`) and `commit-msg` may edit its message alone. `post-commit` runs whatever they were, and its
    /// answer changes nothing.
    pub(super) fn record(
        &self,
        mut held: Box<dyn HeldIndex + 'a>,
        message: &str,
        recording: &Recording,
    ) -> Result<Committed, OpError> {
        let (hooks, git) = (self.hooks, &self.hooks.verbs.ports().git);
        let mut planned = held.planned(recording).map_err(write_failed)?;
        let author = planned.author.clone();
        let told = Told {
            author: Some(&author),
            stops: Some(Stops::Commit),
            ..Told::default()
        };
        if self.verify && hooks.any(&["pre-commit"]) {
            (held, _) = self.lent(held, told, |told| hooks.run("pre-commit", told, &[]))?;
            planned.tree = held.planned(recording).map_err(write_failed)?.tree;
        }
        let mut handed = git
            .hand_message(hooks.place, message)
            .map_err(write_failed)?;
        let names: &[&str] = match self.verify {
            true => &["prepare-commit-msg", "commit-msg"],
            false => &["prepare-commit-msg"],
        };
        let mut message = message.to_string();
        if !planned.nothing && hooks.any(names) {
            (held, message) = self.lent(held, told, |told| {
                for name in names {
                    let source: &[&str] = match *name {
                        "prepare-commit-msg" => &self.source,
                        _ => &[],
                    };
                    message = hooks.edited(name, told, &mut handed, source, &planned)?;
                }
                cleaned(&message).ok_or_else(empty_message)
            })?;
        }
        let committed = held.commit(&message, &planned).map_err(write_failed)?;
        drop(handed);
        hooks.after(Some(&author));
        Ok(committed)
    }

    /// `run` with the index these hooks are told, held again after it where it was let go.
    fn lent<T>(
        &self,
        held: Box<dyn HeldIndex + 'a>,
        told: Told<'_>,
        run: impl FnOnce(&Told<'_>) -> Result<T, OpError>,
    ) -> Result<(Box<dyn HeldIndex + 'a>, T), OpError> {
        if self.kept {
            let done = run(&Told {
                index: Some(held.file()),
                ..told
            })?;
            return Ok((held, done));
        }
        drop(held);
        let index = self.hooks.place.index_told();
        let done = run(&Told {
            index: Some(&index),
            ..told
        })?;
        let git = &self.hooks.verbs.ports().git;
        let held = git.hold_index(self.hooks.place).map_err(write_failed)?;
        Ok((held, done))
    }
}
