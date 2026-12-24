//! `specforge hook <short>.<id> --host <host> --event <event> --on-failure <policy> [--tools …] [--paths …]` (ADR
//! 0292): the command a host's hook runs. The host's event is read from stdin through the host's adapter, filtered by
//! the flags before anything is loaded, and, if it is one the hook fires on, answered by the hook in the project the
//! event's `cwd` is in; the answer is written in the host's protocol. A hook never fails its host: whatever goes wrong answers by the
//! hook's own policy (`on_failure`; the spec guard denies), and allows only where no hook of the project is known to
//! object: outside a project, or for a route a project that can say what it declares does not declare. One that cannot
//! (`specforge.json` missing or refused, an extension that did not load) answers by the policy the line carries
//! (D-35(3)). A hook that reads no graph and writes nothing is answered over the loaded environment, without reading
//! the project's sources (ADR 0324).

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::outcome::Exit;
use crate::terminal::{Stream, Terminal, errln};
use specforge_ops::authoring::hook::{self, Filter};
use specforge_ops::host::render::SPEC_GUARD;
use specforge_ops::host::{Host, HostHookEvent, HostRenderer, HostReply, record};
use specforge_ops::view::ProjectView;
use specforge_project::{CompiledProject, Environment};
use specforge_protocol_types::{HookEvent, OnFailure};

/// The most stdin a host may send; more is a failure of the hook, not a truncated event.
pub(crate) const STDIN_LIMIT: u64 = 4 * 1024 * 1024;

/// How long a hook waits for its host to close stdin: upstream's value (#5784's stdin timer); a hung host must not
/// hold the tool call.
pub(crate) const STDIN_DEADLINE: Duration = Duration::from_secs(3);

/// What a hook does when it cannot answer.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum Policy {
    Allow,
    Deny,
}

/// `specforge hook`'s command line.
#[derive(clap::Args)]
pub(crate) struct Args {
    /// The hook: the extension's short name, a dot and the hook's id (`gsd.write_guard`)
    route: String,

    /// The host that ran it: claude-code, codex or cursor
    #[arg(long)]
    host: String,

    /// The event the hook is wired to: pre_tool, post_tool, pre_commit, user_prompt, session_start, stop,
    /// subagent_start, subagent_stop, pre_compact, statusline or file_changed
    #[arg(long)]
    event: String,

    /// What it answers when the project cannot say what it declares (`specforge.json` missing or refused, an extension
    /// that did not load); not given, a hook that runs before an action denies
    #[arg(long, value_enum)]
    on_failure: Option<Policy>,

    /// Tool classes the hook fires on, comma-separated (empty: any tool)
    #[arg(long, value_delimiter = ',')]
    tools: Vec<String>,

    /// A project-relative glob a path of the tool's input must match, `{spec_root}` the project's spec root; repeat it for several (none: any path)
    #[arg(long)]
    paths: Vec<String>,
}

impl Args {
    /// The hook reads git through its own timed port, not `_ports.git`, so its host never waits on a status.
    pub(crate) fn run(self, terminal: &Terminal, _ports: &specforge_effects::Ports) -> Exit {
        let stdin = read_stdin(|reader| std::thread::Builder::new().spawn(reader).map(drop));
        let cwd = std::env::current_dir().unwrap_or_default();
        // A hook's git status degrades quietly after 1.5 s, as upstream's probes do (ADR 0320).
        let git: specforge_effects::SharedGit = std::sync::Arc::new(specforge_git::Gix::within(
            std::time::Duration::from_millis(1_500),
        ));
        let load = |dir: &Path| crate::project::load_dir(dir).with_git(git);
        self.run_with(stdin, &cwd, load, terminal)
    }

    /// Over `stdin`, or why it was not read (an `Err` answers as an unreadable event); `load` loads the environment at a root, and is called only for an event the hook fires on.
    pub(crate) fn run_with(
        self,
        stdin: Result<Vec<u8>, String>,
        cwd: &Path,
        load: impl FnOnce(&Path) -> Environment,
        terminal: &Terminal,
    ) -> Exit {
        let (Some(host), Some(event)) =
            (Host::from_flag(&self.host), HookEvent::parse(&self.event))
        else {
            errln!(
                terminal,
                "error: unknown host '{}' or event '{}'",
                self.host,
                self.event
            );
            // Exit 2 is the hook's own deny; a refusal of the binary must not read as one (ADR 0324).
            return Exit::Failed;
        };
        let Some(adapter) = specforge_hosts::renderer(host) else {
            return Exit::Passed;
        };
        let reply = answer(&*adapter, &self, event, stdin, cwd, load, terminal);
        // A host reads its hook's answer as JSON; a status line is the one answer that is a line of text.
        if event == HookEvent::Statusline {
            terminal.write_document(Stream::Out, &reply.stdout);
        } else {
            terminal.write_json_text(Stream::Out, &reply.stdout);
        }
        if !reply.stderr.is_empty() {
            terminal.write_document(Stream::Err, &reply.stderr);
        }
        if reply.exit_code == 0 {
            Exit::Passed
        } else {
            Exit::Unjudged
        }
    }
}

/// The host's event, read on a thread `spawn` starts so a host that never closes stdin is answered at the deadline; a
/// reader still blocked then dies with the process. `Err` is why it was not read: a deadline passed, a reader that
/// stopped, or a thread the OS refused, each answered as an unreadable event by the hook's own policy (a secret guard
/// denies).
pub(crate) fn read_stdin(
    spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<()>,
) -> Result<Vec<u8>, String> {
    let (sent, received) = std::sync::mpsc::channel();
    let reader = Box::new(move || {
        let mut stdin = Vec::new();
        // One byte past the limit says it was passed; a stdin that cannot be read is what was read of it.
        let _ = std::io::stdin()
            .take(STDIN_LIMIT + 1)
            .read_to_end(&mut stdin);
        let _ = sent.send(stdin);
    });
    if let Err(why) = spawn(reader) {
        return Err(format!(
            "stdin could not be read: no thread to read it: {why}"
        ));
    }
    received
        .recv_timeout(STDIN_DEADLINE)
        .map_err(|why| match why {
            std::sync::mpsc::RecvTimeoutError::Timeout => {
                format!("stdin was not closed within {} s", STDIN_DEADLINE.as_secs())
            }
            std::sync::mpsc::RecvTimeoutError::Disconnected => {
                "stdin could not be read".to_string()
            }
        })
}

/// The nearest directory at or above `from` that is a project's, and whether its `specforge.json` is there. A project
/// whose file is missing is told by what install left: its record, or a hook line of its own in the host's file (in a
/// user's home that file is every project's, so it tells of none). A linked worktree with no `specforge.json` of its own
/// is its main checkout's project.
fn project_at(from: &Path, adapter: &dyn HostRenderer) -> Option<(PathBuf, bool)> {
    let home = specforge_common::home::user_home();
    let wired = |dir: &Path| {
        home.as_deref() != Some(dir)
            && adapter.merged_paths().iter().any(|file| {
                std::fs::read(dir.join(file))
                    .is_ok_and(|text| String::from_utf8_lossy(&text).contains("specforge hook "))
            })
    };
    from.ancestors().find_map(|dir| {
        if specforge_common::ProjectRoot::is_root(dir) {
            return Some((dir.to_path_buf(), true));
        }
        let missing = dir.join("specforge.json").is_symlink()
            || dir.join(record::path(adapter.host())).is_file()
            || wired(dir);
        missing.then(|| match in_main_checkout(dir) {
            Some(main) if specforge_common::ProjectRoot::is_root(&main) => (main, true),
            _ => (dir.to_path_buf(), false),
        })
    })
}

/// Where `dir`, in a linked worktree, is in the main checkout: the worktree's `.git` is a file that names
/// `<main>/.git/worktrees/<name>`.
fn in_main_checkout(dir: &Path) -> Option<PathBuf> {
    let top = dir.ancestors().find(|top| top.join(".git").exists())?;
    let link = std::fs::read_to_string(top.join(".git")).ok()?;
    let git = top.join(link.strip_prefix("gitdir:")?.trim());
    let main = git
        .parent()
        .filter(|at| at.ends_with(".git/worktrees"))?
        .ancestors()
        .nth(2)?;
    Some(main.join(dir.strip_prefix(top).ok()?))
}

fn answer(
    adapter: &dyn HostRenderer,
    args: &Args,
    event: HookEvent,
    stdin: Result<Vec<u8>, String>,
    process_cwd: &Path,
    load: impl FnOnce(&Path) -> Environment,
    terminal: &Terminal,
) -> HostReply {
    let nothing = HostReply::default();
    let written = args.on_failure.map(|policy| match policy {
        Policy::Allow => OnFailure::Allow,
        Policy::Deny => OnFailure::Deny,
    });
    let installed = hook::policy(event, written);
    let parsed = match stdin {
        Err(why) => Err(why),
        Ok(stdin) if stdin.len() as u64 > STDIN_LIMIT => Err(format!(
            "the event is over {} MiB",
            STDIN_LIMIT / (1024 * 1024)
        )),
        Ok(stdin) => adapter.read_event(&stdin).map_err(|why| why.to_string()),
    };
    let mut read = match parsed {
        Ok(read) => read,
        Err(why) => {
            errln!(terminal, "hook {}: {why}", args.route);
            // An event that cannot be read cannot be judged: the hook's own policy answers, as for a trap.
            let Some((root, configured)) = project_at(process_cwd, adapter) else {
                return nothing;
            };
            let event = HostHookEvent {
                event,
                host: args.host.clone(),
                ..HostHookEvent::default()
            };
            let answer = if configured {
                let project = CompiledProject::unread(Arc::new(load(&root)));
                hook::unreadable(&ProjectView::of(&project), &args.route, installed, &why)
            } else {
                hook::missing(&root, &args.route, installed, &event).answer
            };
            return adapter.write_answer(&event, &answer);
        }
    };
    let cwd = read
        .cwd
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| process_cwd.to_path_buf());
    // The project is found before the filter needs its paths made relative; outside one, the hook is a no-op.
    let Some((root, configured)) = project_at(&cwd, adapter) else {
        return nothing;
    };
    let config = specforge_common::read_project_config(&root);
    let sources = config.config.sources(&root);
    let filter = Filter::new(
        event,
        args.tools.clone(),
        &args.paths,
        &root,
        (config.found && config.problems.is_empty()).then(|| sources.dir()),
    );
    if !filter.matches(&read, &root, &cwd) {
        return nothing;
    }
    // The event is the hook's: a commit is the host's pre event.
    read.event = event;
    let outcome = if configured {
        judged(args, installed, load(&root), &read, terminal)
    } else {
        hook::missing(&root, &args.route, installed, &read)
    };
    if !outcome.stderr.is_empty() {
        terminal.write_document(Stream::Err, &outcome.stderr);
    }
    adapter.write_answer(&read, &outcome.answer)
}

/// What the hook answers `event` over the loaded project `env`.
fn judged(
    args: &Args,
    installed: OnFailure,
    env: Environment,
    event: &HostHookEvent,
    terminal: &Terminal,
) -> hook::Outcome {
    // The spec guard reads the graph for the spec root; an unknown route is answered from the registries alone.
    let compile = args.route == SPEC_GUARD
        || env.registries().hook(&args.route).is_some_and(|h| {
            specforge_protocol_types::Inputs(&h.item.inputs).graph() || h.item.writes
        });
    let project = if compile {
        CompiledProject::of(env)
    } else {
        CompiledProject::unread(Arc::new(env))
    };
    let view = ProjectView::of(&project);
    let caller = crate::caller::of(false, crate::outcome::OutputFormat::Human, terminal);
    hook::run(&view, &args.route, installed, event, caller)
}
