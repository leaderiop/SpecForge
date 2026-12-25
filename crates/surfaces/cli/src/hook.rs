//! `specforge hook <short>.<id> --host <host> --event <event> --on-failure <policy> [--tools …] [--paths …]` (ADR
//! 0292): the command a host's hook runs. The host's event is read from stdin through the host's adapter, filtered by
//! the flags before anything is loaded, and, if it is one the hook fires on, answered by the hook in each project that
//! judges it ([`projects`]): the ones its files are in, or the one of its folder, and the one whose line runs, where any
//! deny denies (D-36(6)); one that cannot say what it declares only where this hook guards it (D-37(4)). The answer is
//! written in the host's protocol. A hook never fails its host: whatever goes wrong answers by the hook's own policy (`on_failure`; the spec guard denies), and allows only where no hook of the project
//! is known to object: outside a project, or for a route a project that can say what it declares does not declare. One
//! that cannot (`specforge.json` missing or refused, an extension that did not load, or had the hook refused) answers by
//! the policy the line carries, and denies only what stops an action (D-35(3), D-36(4)(5)). A hook that reads no graph
//! and writes nothing is answered over the loaded environment, without reading the project's sources (ADR 0324).

mod projects;
mod runs;

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::outcome::Exit;
use crate::terminal::{Stream, Terminal, errln};
use specforge_ops::authoring::hook::{self, Filter};
use specforge_ops::host::render::SPEC_GUARD;
use specforge_ops::host::{Host, HostHookEvent, HostRenderer, HostReply};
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

/// Where a hook process started: its own folder, and the one its host says it started in; and the files whose hooks run
/// in every project.
pub(crate) struct Started {
    pub(crate) process: PathBuf,
    pub(crate) host: Option<PathBuf>,
    pub(crate) everywhere: Vec<PathBuf>,
}

impl Args {
    /// The hook reads git through its own timed port, not `_ports.git`, so its host never waits on a status.
    pub(crate) fn run(self, terminal: &Terminal, _ports: &specforge_effects::Ports) -> Exit {
        let stdin = read_stdin(|reader| std::thread::Builder::new().spawn(reader).map(drop));
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let home = specforge_common::home::user_home();
        let at = Started {
            process: std::env::current_dir().unwrap_or_default(),
            host: Host::from_flag(&self.host).and_then(|host| projects::started(host, var)),
            everywhere: (specforge_hosts::renderers().iter())
                .flat_map(|host| host.hook_files().everywhere(home.as_deref(), var))
                .collect(),
        };
        // A hook's git status degrades quietly after 1.5 s, as upstream's probes do (ADR 0320).
        let git: specforge_effects::SharedGit = Arc::new(specforge_git::Gix::within(
            std::time::Duration::from_millis(1_500),
        ));
        let load = |dir: &Path| crate::project::load_dir(dir).with_git(Arc::clone(&git));
        self.run_with(stdin, &at, load, terminal)
    }

    /// Over `stdin`, or why it was not read (an `Err` answers as an unreadable event); `load` loads the environment at a root, and is called only for an event the hook fires on, once for each project that judges it.
    pub(crate) fn run_with(
        self,
        stdin: Result<Vec<u8>, String>,
        at: &Started,
        load: impl Fn(&Path) -> Environment,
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
        let reply = answer(&*adapter, &self, event, stdin, at, load, terminal);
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

fn answer(
    adapter: &dyn HostRenderer,
    args: &Args,
    event: HookEvent,
    stdin: Result<Vec<u8>, String>,
    at: &Started,
    load: impl Fn(&Path) -> Environment,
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
    // An event that cannot be read cannot be judged: the hook's own policy answers, as for a trap.
    let unread = parsed.as_ref().err().cloned();
    let mut read = parsed.unwrap_or_else(|_| HostHookEvent {
        event,
        host: args.host.clone(),
        ..HostHookEvent::default()
    });
    if let Some(why) = &unread {
        errln!(terminal, "hook {}: {why}", args.route);
    }
    let cwd = match &read.cwd {
        Some(cwd) => at.process.join(cwd),
        None => at.process.clone(),
    };
    // Once: nothing reads a path of the event against another folder.
    read.cwd = Some(cwd.display().to_string());
    let scene = projects::Scene {
        adapter,
        route: &args.route,
        started: at.host.clone(),
        process: &at.process,
        everywhere: &at.everywhere,
    };
    // The projects are found before the filter needs its paths made relative; outside one, the hook is a no-op.
    let mut outcomes = Vec::new();
    for judge in scene.judges(&read, &cwd) {
        let root = &judge.root;
        read.worktree = judge.worktree.clone();
        // A neighbour or a fixture that is broken and was never guarded holds nobody's call.
        let guarded = scene.guarded(&judge);
        if !judge.configured && !guarded {
            continue;
        }
        let load = |root: &Path| {
            let env = load(root);
            (guarded || !hook::cannot_say(&env, &args.route)).then_some(env)
        };
        if let Some(why) = &unread {
            outcomes.push(if judge.configured {
                let Some(env) = load(root) else { continue };
                let project = CompiledProject::unread(Arc::new(env));
                let view = ProjectView::of(&project);
                hook::unreadable(&view, &args.route, installed, event, why)
            } else {
                hook::missing(root, &args.route, installed, &read)
            });
            continue;
        }
        let config = specforge_common::read_project_config(root);
        let sources = config.config.sources(root);
        // The line's globs are read from its own project: another one's hook says which of its paths it judges.
        let globs = match judge.of_line || !judge.configured {
            true => args.paths.as_slice(),
            false => &[],
        };
        let filter = Filter::new(
            event,
            args.tools.clone(),
            globs,
            root,
            (config.found && config.problems.is_empty()).then(|| sources.dir()),
        );
        if !filter.matches(&read, root) {
            continue;
        }
        // The event is the hook's: a commit is the host's pre event.
        let asked = HostHookEvent {
            event,
            ..read.clone()
        };
        outcomes.push(if judge.configured {
            let Some(env) = load(root) else { continue };
            judged(args, installed, env, &asked, terminal)
        } else {
            hook::missing(root, &args.route, installed, &asked)
        });
        // A status line is one project's, the nearest.
        if event == HookEvent::Statusline {
            break;
        }
    }
    if outcomes.is_empty() {
        return nothing;
    }
    read.event = event;
    let outcome = hook::together(outcomes);
    if unread.is_none() && !outcome.stderr.is_empty() {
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
