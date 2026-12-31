//! Which projects judge an event (D-36(6)). A guard judges a file by the project the file is in, and a call that names
//! no file by the project of the event's folder; the project whose installed line runs judges too, so neither a `cd`, a
//! nested project nor an event that names no folder opens a guard. A project that cannot say what it declares judges only
//! where the hook that runs is installed in it ([`Scene::guarded`]). No line says where its project is, since a team
//! commits the file it is in: the host says it to the process, or the line is found in the host's file at or above the
//! event's folder.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use specforge_effects::RealFs;
use specforge_hosts::runs;
use specforge_ops::authoring::hook::{path_names, stops_an_action};
use specforge_ops::host::{Host, HostHookEvent, HostRenderer, record};

/// One project an event is judged by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Judge {
    /// Its root, where its `specforge.json` is, or was.
    pub(super) root: PathBuf,
    /// The folder of a linked worktree that stands for the root: a worktree with no `specforge.json` of its own is
    /// judged as the same path of its main checkout.
    pub(super) worktree: Option<PathBuf>,
    /// Whether its `specforge.json` is there.
    pub(super) configured: bool,
    /// Whether the line that runs is its own, so the line's path globs are its hook's.
    pub(super) of_line: bool,
}

/// Where an event happened, and what says whose line runs.
pub(super) struct Scene<'a> {
    pub(super) adapter: &'a dyn HostRenderer,
    pub(super) route: &'a str,
    /// The folder the host started in, when it tells its hooks ([`started`]).
    pub(super) started: Option<PathBuf>,
    /// The hook process's own folder.
    pub(super) process: &'a Path,
    /// The files whose hooks run in every project, of every host.
    pub(super) everywhere: &'a [PathBuf],
}

/// The folder `host` tells its hooks it started in, `var` reading the environment.
pub(super) fn started(host: Host, var: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let names: &[&str] = match host {
        Host::ClaudeCode => &["CLAUDE_PROJECT_DIR"],
        Host::Cursor => &["CURSOR_PROJECT_DIR", "CLAUDE_PROJECT_DIR"],
        Host::Codex => &[],
    };
    (names.iter().filter_map(|name| var(name))).find(|dir| dir.is_absolute())
}

impl Scene<'_> {
    /// The projects that judge `event`, which happened in `cwd`, each once: the ones its files are in when the event stops
    /// an action, the one of `cwd` for an event that names no file of a project, and the ones whose installed line runs. None:
    /// the event is no project's.
    pub(super) fn judges(&self, event: &HostHookEvent, cwd: &Path) -> Vec<Judge> {
        let here = self.project_at(cwd);
        let mut found: Vec<Judge> = Vec::new();
        let mut add = |judge: Judge| match found.iter_mut().find(|known| same(known, &judge)) {
            Some(known) => {
                known.of_line |= judge.of_line;
                known.worktree = known.worktree.take().or(judge.worktree);
            }
            None => {
                // As the event's folder spells it, which is how the person named it.
                let root = (here.iter().find(|here| same(here, &judge)))
                    .map_or(judge.root, |here| here.root.clone());
                found.push(Judge { root, ..judge });
            }
        };
        let names = match &event.tool {
            Some(tool) if stops_an_action(event.event) => path_names(tool),
            _ => Vec::new(),
        };
        let of_files: Vec<Option<Judge>> = (names.iter())
            .map(|name| self.project_at(&RealFs::landing(&cwd.join(name))))
            .collect();
        let elsewhere = of_files.is_empty() || of_files.iter().any(Option::is_none);
        of_files.into_iter().flatten().for_each(&mut add);
        if elsewhere {
            here.clone().into_iter().for_each(&mut add);
        }
        let lines = self.of_the_line(cwd);
        // A line found in no host file here is read as the nearest project's own.
        let lines = if lines.is_empty() {
            here.clone().into_iter().collect()
        } else {
            lines
        };
        (lines.into_iter())
            .map(|judge| Judge {
                of_line: true,
                ..judge
            })
            .for_each(&mut add);
        found
    }

    /// Whether the hook that runs guards `judge`'s project: the line is its own, or a file some host runs hooks from runs
    /// one of its route: one of the project, or of the worktree that stands for it, a person's local settings there among
    /// them, or one whose hooks run in every project (D-38(5)). A file that cannot be read may hold it.
    pub(super) fn guarded(&self, judge: &Judge) -> bool {
        let line = format!("specforge hook {} ", self.route);
        let holds = |file: &Path| match std::fs::read(file) {
            Ok(text) => runs(&text, &line),
            Err(e) => !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory),
        };
        let hosts = specforge_hosts::renderers();
        let of_project = || (hosts.iter()).flat_map(|host| host.hook_files().project);
        judge.of_line
            || (std::iter::once(&judge.root).chain(&judge.worktree))
                .any(|dir| of_project().any(|file| holds(&dir.join(file))))
            || self.everywhere.iter().any(|file| holds(file))
    }

    /// The projects whose installed line may be the one that runs: the one the host started in when it says so, else
    /// each at or above the event's folder or the process's whose host file holds the line.
    fn of_the_line(&self, cwd: &Path) -> Vec<Judge> {
        if let Some(judge) = self.started.as_ref().and_then(|dir| self.project_at(dir)) {
            return vec![judge];
        }
        let line = format!("specforge hook {} ", self.route);
        (cwd.ancestors().chain(self.process.ancestors()))
            .filter(|dir| self.wired(dir, &line))
            .filter_map(|dir| self.project_at(dir))
            .collect()
    }

    /// The project `from` is in: the nearest directory at or above it that is one. One whose `specforge.json` is missing
    /// is told by what install left: its record, or a hook line of its own in the host's file. In a linked worktree that
    /// has none, the same directory of its main checkout is asked, before what is above the worktree.
    fn project_at(&self, from: &Path) -> Option<Judge> {
        let is_root = specforge_common::ProjectRoot::is_root;
        let told = |dir: &Path| {
            dir.join("specforge.json").is_symlink()
                || dir.join(record::path(self.adapter.host())).is_file()
                || self.wired(dir, "specforge hook ")
        };
        let linked = linked_worktree(from);
        let within: Vec<&Path> = (from.ancestors())
            .take_while(|dir| linked.as_ref().is_none_or(|(top, _)| dir.starts_with(top)))
            .collect();
        let main_of = |dir: &Path| {
            let (top, main) = linked.as_ref()?;
            Some(main.join(dir.strip_prefix(top).ok()?))
        };
        let of_main = |dir: &Path, asked: &dyn Fn(&Path) -> bool| {
            let root = main_of(dir).filter(|main| asked(main))?;
            Some(Judge {
                configured: is_root(&root),
                root,
                worktree: Some(dir.to_path_buf()),
                of_line: false,
            })
        };
        let own = within.iter().find_map(|dir| {
            let configured = is_root(dir);
            if !configured && !told(dir) {
                return None;
            }
            let own = Judge {
                root: dir.to_path_buf(),
                worktree: None,
                configured,
                of_line: false,
            };
            match configured {
                true => Some(own),
                false => of_main(dir, &is_root).or(Some(own)),
            }
        });
        own.or_else(|| {
            (within.iter()).find_map(|dir| of_main(dir, &|main| is_root(main) || told(main)))
        })
        .or_else(|| self.project_at(linked.as_ref()?.0.parent()?))
    }

    /// Whether a file of `dir` the host runs hooks from runs `line`. A file whose hooks run in every project tells of
    /// none, nor does any in the user's home, however either is spelled.
    fn wired(&self, dir: &Path, line: &str) -> bool {
        let home = specforge_common::home::user_home();
        self.adapter.hook_files().project.iter().any(|file| {
            let file = dir.join(file);
            std::fs::read(&file).is_ok_and(|text| runs(&text, line))
                && !self.everywhere.iter().any(|own| real(own) == real(&file))
                && home.as_deref().is_none_or(|home| real(home) != real(dir))
        })
    }
}

/// `path` with no link on its way, or as it is when it cannot be followed.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether two judges are one project, whatever link each was reached through: a main checkout is the one its worktree
/// stands for, two worktrees are not one another.
fn same(a: &Judge, b: &Judge) -> bool {
    let one_worktree = match (&a.worktree, &b.worktree) {
        (Some(a), Some(b)) => real(a) == real(b),
        _ => true,
    };
    one_worktree && real(&a.root) == real(&b.root)
}

/// The linked worktree `from` is in and its main checkout: the worktree's `.git` is a file that names
/// `<main>/.git/worktrees/<name>`, and that names it back, as only a real one's does.
fn linked_worktree(from: &Path) -> Option<(PathBuf, PathBuf)> {
    let top = from.ancestors().find(|top| top.join(".git").exists())?;
    let link = std::fs::read_to_string(top.join(".git")).ok()?;
    let git = top.join(link.strip_prefix("gitdir:")?.trim());
    let back = std::fs::read_to_string(git.join("gitdir")).ok()?;
    let real = |path: PathBuf| std::fs::canonicalize(path).ok();
    if real(git.join(back.trim()))? != real(top.join(".git"))? {
        return None;
    }
    let main = git
        .parent()
        .filter(|at| at.ends_with(".git/worktrees"))?
        .ancestors()
        .nth(2)?;
    Some((top.to_path_buf(), main.to_path_buf()))
}
