//! The `specforge` binary: each command's arguments, the terminal it writes to and asks from, and the exit code
//! it ends with. A core command turns its arguments into a request to `specforge-ops` and presents the outcome
//! (ADR 0029); `specforge mcp` serves `specforge-mcp` over stdio. Extension commands are read from the loaded
//! extensions' declarations.

#![deny(clippy::print_stderr)]

mod add;
mod analyze;
mod anchors;
mod asking;
#[cfg(test)]
#[path = "../build/commit.rs"]
mod build_commit;
mod caller;
mod check;
mod collect;
mod context;
mod diff;
mod doctor;
mod edit;
mod effects;
mod explain;
mod explore;
mod export;
mod extension_authoring;
mod extension_command;
mod extensions;
mod format;
mod grants;
mod harness;
mod hook;
#[cfg(test)]
mod hosts_tests;
mod infer_guide;
mod infer_status;
mod init;
mod install;
mod login;
mod mcp;
mod migrate;
mod model;
mod new;
mod notes;
mod options;
mod outcome;
mod outline;
mod pick;
mod project;
mod prompt;
mod providers;
mod publish;
mod query;
mod refs;
mod remove;
mod review;
mod scaffold;
mod search;
mod settings;
#[cfg(test)]
mod settings_tests;
mod shown;
mod stats;
mod terminal;
mod trace;
mod update;
mod verbs;
mod watch;

use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use outcome::Exit;
use specforge_effects::Ports;
use std::sync::Arc;
use terminal::{Stream, Terminal};

/// What `--version` prints after `specforge `: the package version, then the commit the build was made from
/// (when it knew it) and the extension protocol this binary speaks, `0.3.0 (9229143f5, protocol 2.0.0)`.
fn version() -> String {
    let protocol = specforge_protocol_types::PROTOCOL_VERSION;
    match env!("SPECFORGE_COMMIT") {
        "" => format!(
            "{} (protocol {protocol}{SOURCE_BUILTINS})",
            env!("CARGO_PKG_VERSION")
        ),
        commit => format!(
            "{} ({commit}, protocol {protocol}{SOURCE_BUILTINS})",
            env!("CARGO_PKG_VERSION")
        ),
    }
}

/// A source build (`source-builtins`, ADR 0395) names the `gsd_core.wasm` it embeds after its protocol: the gsd
/// suite's harness refuses a binary that names none, or one older than that file.
#[cfg(feature = "source-builtins")]
const SOURCE_BUILTINS: &str = concat!(
    ", source builtins: ",
    env!("SPECFORGE_SOURCE_GSD_CORE_WASM")
);
#[cfg(not(feature = "source-builtins"))]
const SOURCE_BUILTINS: &str = "";

#[derive(Parser)]
#[command(
    name = "specforge",
    version = version(),
    about = "SpecForge compiler",
    after_help = "Extensions add commands: specforge <extension> <command>, e.g. `specforge gsd progress-report`.\n`specforge <extension> --help` lists an extension's commands."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize a new SpecForge project
    Init(init::Args),
    /// Validate .spec files and report diagnostics
    Check(check::Args),
    /// Export spec graph to stdout in various formats
    Export(export::Args),
    /// Output the Graph Protocol schema
    Schema(export::SchemaArgs),
    /// Render the logical data model (entity kinds, fields, relationships)
    Model(model::Args),
    /// Render the extension architecture (dependencies, enhancements, contributions)
    Outline(outline::Args),
    /// Query the graph at multiple resolutions
    Query(query::Args),
    /// Show an entity's thread along its kind's route, its traceability chain, or every entity's
    Trace(trace::Args),
    /// Read the context a route of an extension declares for one entity: its core sections whole, then its enrich
    /// sections in declared order within the route's allowance, with a digest
    Context(context::Args),
    /// Format .spec files
    Format(format::Args),
    /// Show project statistics
    Stats(stats::Args),
    /// Where to start reading the graph: starting points, hubs and unconnected entities
    Explore(explore::Args),
    /// The source places an entity is anchored to, or the entities a source file's facts are anchored to
    Anchors(anchors::Args),
    /// List the references to an entity: where other entities name it, or where it names them
    Refs(refs::Args),
    /// Name the nodes and edges that changed between two snapshots of the project
    Diff(diff::Args),
    /// Entities that count and that nothing proves, around an entity or in the whole graph
    Review(review::Args),
    /// What to look for in code to write a kind's entities
    InferGuide(infer_guide::Args),
    /// Render an extension's prompt: `specforge prompt <extension>.<prompt> [arguments]`
    Prompt(prompt::Args),
    /// Install an extension
    Add(add::Args),
    /// Remove an installed extension
    Remove(remove::Args),
    /// List the project's extensions: enabled, locked or loaded
    Extensions(extensions::Args),
    /// Publish an extension to the registry that serves its name: its binary,
    /// and the declaration read from it as the package's manifest
    Publish(publish::Args),
    /// Search the project's entities by text, kind, field or reference
    Search(search::Args),
    /// Run static analysis passes over the compiled project
    Analyze(analyze::Args),
    /// Watch a project and rebuild incrementally on changes
    Watch(watch::Args),
    New(new::Args),
    /// Set a field (or --title) of an entity
    Set(edit::SetArgs),
    /// Remove a field of an entity
    Unset(edit::UnsetArgs),
    /// Add a reference, or a verify obligation, to an entity (on a kind that accepts no verify, W158 reports it)
    Link(edit::LinkArgs),
    /// Remove a reference, or a verify obligation, from an entity (the way to clear W158 on a kind that accepts no verify)
    Unlink(edit::LinkArgs),
    /// Delete an entity
    Delete(edit::DeleteArgs),
    /// Update installed extensions to latest compatible versions
    Update(update::Args),
    /// Authenticate with a registry
    Login(login::Args),
    /// Remove registry credentials
    Logout(login::LogoutArgs),
    /// List configured providers
    Providers(providers::Args),
    /// List each extension's settings: the value, where it came from, what it gates and each secret's status
    ///
    /// `settings set` and `settings unset` write one setting of specforge.json (ADR 0296).
    Settings(settings::Args),
    /// List what the project's extensions may make the host do and this machine's approvals of it
    ///
    /// `grants approve` and `grants revoke` change the approvals, kept in the user's consent store (ADR 0335).
    Grants(grants::Args),
    /// Run the project's test runners and record which entities their tests prove
    Collect(collect::Args),
    /// The harness ledger: specforge-harness records the values only a command's plan sets
    Harness {
        #[command(subcommand)]
        action: harness::Action,
    },
    /// Run one hook for a host's event: read from stdin, answered on stdout in the host's own protocol
    Hook(hook::Args),
    /// Render the project's agents, skills, slash commands and hooks into a host's files, idempotently
    Install(install::InstallArgs),
    /// Remove exactly the host files and entries install wrote
    Uninstall(install::UninstallArgs),
    /// Run health checks on installed extensions
    Doctor(doctor::Args),
    /// Start MCP server (JSON-RPC over stdio)
    Mcp(mcp::Args),
    /// Migrate .spec files to the current format: the version header, a title for every block that has none, and the reference lists a file's blocks repeat moved into its `defaults`
    Migrate(migrate::Args),
    /// Generate shell completions: the built-in commands, and the commands
    /// of the extensions the project at --path enables
    Completions {
        /// Target shell
        #[arg(value_enum)]
        shell: Shell,

        #[command(flatten)]
        project: project::ProjectArg,
    },
    /// Explain a diagnostic code
    Explain(explain::Args),
    /// Show inference progress (analyzed files, gaps, stale entries)
    InferStatus(infer_status::Args),
    /// Extension authoring commands
    Extension {
        #[command(subcommand)]
        action: extension_authoring::Action,
    },
    /// Stat, list, search, change and digest files in the project's roots: the Fs port for people and agents
    /// (ADR 0339)
    Files {
        #[command(subcommand)]
        action: verbs::files::Action,
    },
    /// Send an HTTP request under the project's effects ceiling: its answer as JSON, a declared secret attached by
    /// --secret and never shown (ADR 0339)
    Http {
        #[command(subcommand)]
        action: verbs::http::Action,
    },
    /// Read and change the repository the project is in, with no git program: its place, history and status, and
    /// commits, branches, worktrees and merges under the effects ceiling, as JSON (ADR 0339)
    Git {
        /// Run as if typed in this directory, as `git -C` runs: its project, the repository it is in, and every
        /// typed path read from it
        #[arg(long = "in", value_name = "DIR", global = true)]
        in_dir: Option<std::path::PathBuf>,
        #[command(subcommand)]
        action: verbs::git::Action,
    },
    /// Run a program: its output and exit pass through (124 at --deadline, 127 not found, 126 cannot start), or
    /// --format json captures them (ADR 0339)
    Run(verbs::run::RunArgs),
    /// Wait until a URL answers, a file changes or a line matches, or for a time: exit 0 when it holds, 124 when the
    /// time runs out first (ADR 0342)
    Wait(verbs::wait::WaitArgs),
    /// An extension's command: `specforge <extension> <command>`, e.g.
    /// `specforge gsd progress-report` (the project's extensions declare them)
    #[command(external_subcommand)]
    External(Vec<String>),
}

/// The command tree `specforge` declares, with `new`'s command line ([`new::command`]) in place of the words its
/// clap tree takes unread: what completions and the tree's tests read.
fn declared() -> clap::Command {
    Cli::command().mut_subcommand("new", |tree| {
        new::command(None).display_order(tree.get_display_order())
    })
}

fn main() {
    // A program the runner started is in its own group, out of the terminal's reach: Ctrl-C ends it here.
    specforge_process::stop_on_interrupt();
    let terminal = Terminal::process();
    let cli = Cli::try_parse().unwrap_or_else(|error| {
        let words: Vec<String> = std::env::args_os()
            .skip(1)
            .map(|word| word.to_string_lossy().into_owned())
            .collect();
        let code = match words.split_first() {
            // `prompt` answers in the format asked for, as an extension's own command does.
            Some((name, rest)) if name == "prompt" => {
                extension_command::usage_refusal(error, rest, &terminal)
            }
            _ => terminal.clap_error(error),
        };
        terminal.flush();
        // clap exits 2 on a usage error, which a host reads as a block; `hook` refuses with 1 (ADR 0324).
        let hook = words.first().is_some_and(|name| name == "hook");
        std::process::exit(if hook { code.min(1) } else { code })
    });
    let ports = ports();

    let exit_code = match cli.command {
        // An extension command's exit code is its own (ADR 0011).
        Commands::External(argv) => {
            let builtins: Vec<String> = Cli::command()
                .get_subcommands()
                .map(|c| c.get_name().to_string())
                .collect();
            extension_command::run(&argv, &builtins, &terminal, &ports)
        }
        // A program's exit code is its own (ADR 0339 D4).
        Commands::Run(args) => args.run(&terminal, &ports),
        // 124 when its time ran out first (ADR 0342).
        Commands::Wait(args) => args.run(&terminal, &ports),
        command => run(command, &terminal, &ports).code(),
    };
    terminal.flush();
    std::process::exit(exit_code);
}

/// The CLI's composition root (ADR 0335): the effect plane's adapters, built once and passed to every command.
fn ports() -> Ports {
    let process: specforge_effects::SharedProcess = Arc::new(specforge_process::Runner);
    Ports {
        git: Arc::new(specforge_git::Gix::default()),
        process,
        http: Arc::new(specforge_http::Client::new()),
        fs: Arc::new(specforge_fs::LocalFs),
    }
}

/// `specforge completions`: the built-ins, and the commands the extensions
/// of the project at `--path` contribute (`specforge gsd ...`). A path
/// that does not exist is refused like on every command.
fn completions(shell: Shell, project: &project::ProjectArg, terminal: &Terminal) -> Exit {
    let root = match project.root() {
        Ok(root) => root,
        Err(error) => {
            return outcome::Refusal::fixed().report(terminal, &error);
        }
    };
    let mut cmd = extension_command::with_extension_commands(declared(), &root, shell);
    // A document that holds what an extension declares: a shell completes a value by its exact text.
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut cmd, "specforge", &mut script);
    let script = String::from_utf8(script).expect("a completion script is UTF-8");
    terminal.write_document(Stream::Out, &script);
    Exit::Passed
}

/// Run one core command at `terminal`.
fn run(command: Commands, terminal: &Terminal, ports: &Ports) -> Exit {
    match command {
        Commands::Init(args) => args.run(terminal),
        Commands::Check(args) => args.run(terminal, ports),
        Commands::Export(args) => args.run(terminal, ports),
        Commands::Schema(args) => args.run(terminal, ports),
        Commands::Model(args) => args.run(terminal, ports),
        Commands::Outline(args) => args.run(terminal, ports),
        Commands::Query(args) => args.run(terminal, ports),
        Commands::Trace(args) => args.run(terminal, ports),
        Commands::Context(args) => args.run(terminal, ports),
        Commands::Format(args) => args.run(terminal),
        Commands::Stats(args) => args.run(terminal, ports),
        Commands::Explore(args) => args.run(terminal, ports),
        Commands::Anchors(args) => args.run(terminal, ports),
        Commands::Refs(args) => args.run(terminal, ports),
        Commands::Diff(args) => args.run(terminal, ports),
        Commands::Review(args) => args.run(terminal, ports),
        Commands::InferGuide(args) => args.run(terminal, ports),
        Commands::Prompt(args) => args.run(terminal, ports),
        Commands::Add(args) => args.run(terminal, ports),
        Commands::Analyze(args) => args.run(terminal, ports),
        Commands::Watch(args) => args.run(terminal, ports),
        Commands::New(args) => args.run(terminal, ports),
        Commands::Set(args) => args.run(terminal, ports),
        Commands::Unset(args) => args.run(terminal, ports),
        Commands::Link(args) => args.run(true, terminal, ports),
        Commands::Unlink(args) => args.run(false, terminal, ports),
        Commands::Delete(args) => args.run(terminal, ports),
        Commands::Remove(args) => args.run(terminal, ports),
        Commands::Extensions(args) => args.run(terminal, ports),
        Commands::Publish(args) => args.run(terminal, ports),
        Commands::Search(args) => args.run(terminal, ports),
        Commands::Update(args) => args.run(terminal, ports),
        Commands::Login(args) => args.run(terminal, ports),
        Commands::Logout(args) => args.run(terminal, ports),
        Commands::Providers(args) => args.run(terminal, ports),
        Commands::Settings(args) => args.run(terminal, ports),
        Commands::Grants(args) => args.run(terminal, ports),
        Commands::Collect(args) => args.run(terminal, ports),
        Commands::Harness { action } => action.run(terminal, ports),
        Commands::Hook(args) => args.run(terminal, ports),
        Commands::Install(args) => args.run(terminal, ports),
        Commands::Uninstall(args) => args.run(terminal, ports),
        Commands::Doctor(args) => args.run(terminal, ports),
        Commands::Mcp(args) => args.run(terminal, ports),
        Commands::Completions { shell, project } => completions(shell, &project, terminal),
        Commands::Explain(args) => args.run(terminal),
        Commands::Migrate(args) => args.run(terminal),
        Commands::InferStatus(args) => args.run(terminal, ports),
        Commands::Files { action } => action.run(terminal, ports),
        Commands::Http { action } => action.run(terminal, ports),
        Commands::Git { in_dir, action } => {
            verbs::git::run(in_dir.as_deref(), action, terminal, ports)
        }
        Commands::External(_) => unreachable!("main runs an extension command itself"),
        Commands::Run(_) => unreachable!("main runs a program itself"),
        Commands::Wait(_) => unreachable!("main waits itself"),
        Commands::Extension { action } => action.run(terminal, ports),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plain long help of `command` and of each subcommand under it,
    /// by the snapshot name `help_root` or `help_<path joined by _>`.
    fn pin_help(command: &clap::Command, path: &[String]) {
        let name = if path.is_empty() {
            "help_root".to_string()
        } else {
            format!("help_{}", path.join("_"))
        };
        insta::assert_snapshot!(name, command.clone().render_long_help().to_string());
        for sub in command.get_subcommands() {
            // The generated `help` command and the external-subcommand
            // placeholder have no help of their own to pin.
            if sub.get_name() == "help" || sub.is_allow_external_subcommands_set() {
                continue;
            }
            let mut below = path.to_vec();
            below.push(sub.get_name().to_string());
            pin_help(sub, &below);
        }
    }

    /// Every core command's `--help` is pinned, so moving the arguments out
    /// of this file cannot change a byte of it.
    #[test]
    fn every_core_command_help_is_pinned() {
        let mut root = declared();
        root.build();
        pin_help(&root, &[]);
    }

    /// `CORE_COMMANDS`, which the registry reads to report E114, is the clap tree's list of core commands.
    #[test]
    fn core_commands_are_the_declared_tree() {
        let mut root = declared();
        root.build();
        let mut tree: Vec<&str> = root
            .get_subcommands()
            .filter(|sub| sub.get_name() != "help" && !sub.is_allow_external_subcommands_set())
            .map(clap::Command::get_name)
            .collect();
        tree.sort_unstable();
        let mut listed = specforge_common::structural::CORE_COMMANDS.to_vec();
        listed.sort_unstable();
        assert_eq!(tree, listed);
    }

    /// The problem with the CLI twin `line`, if it is not a declared command with its flags: its plain words name
    /// nested subcommands of `root`, and each `--flag` is a long argument of the last one.
    fn twin_problem(root: &clap::Command, line: &str) -> Option<String> {
        let mut command = root;
        let (flags, plain): (Vec<&str>, Vec<&str>) =
            line.split(' ').partition(|w| w.starts_with("--"));
        for word in plain {
            match command.find_subcommand(word) {
                Some(sub) => command = sub,
                None => return Some(format!("`specforge {line}`: no command `{word}`")),
            }
        }
        flags
            .into_iter()
            .find(|flag| {
                !command
                    .get_arguments()
                    .any(|a| a.get_long().is_some_and(|long| flag[2..] == *long))
            })
            .map(|flag| format!("`specforge {line}`: no flag `{flag}`"))
    }

    #[specforge_test_macros::test(requirement = "FEATURE-066")]
    fn every_engine_twin_is_a_declared_command() {
        let mut root = declared();
        root.build();
        let problems: Vec<String> = specforge_protocol_types::engine_tools::ENGINE_TOOLS
            .iter()
            .flat_map(|tool| tool.cli.iter())
            .filter_map(|line| twin_problem(&root, line))
            .collect();
        assert!(problems.is_empty(), "{problems:#?}");
        assert!(twin_problem(&root, "query --nope").is_some());
        assert!(twin_problem(&root, "nope").is_some());
    }

    /// The commands that read no project: they take no `--path`.
    const NO_PROJECT: [&str; 7] = [
        "init",
        // The host runs it from its own cwd, which names the project.
        "hook",
        "mcp",
        "extension",
        "extension init",
        "extension build",
        "extension validate",
    ];

    /// Every command of the tree under `command` (not the generated `help`
    /// nor the external-subcommand placeholder), by its path from the root.
    fn commands<'a>(
        command: &'a clap::Command,
        at: &str,
        found: &mut Vec<(String, &'a clap::Command)>,
    ) {
        for sub in command.get_subcommands() {
            if sub.get_name() == "help" || sub.is_allow_external_subcommands_set() {
                continue;
            }
            let name = if at.is_empty() {
                sub.get_name().to_string()
            } else {
                format!("{at} {}", sub.get_name())
            };
            found.push((name.clone(), sub));
            commands(sub, &name, found);
        }
    }

    #[specforge_test_macros::test(requirement = "FEATURE-106")]
    fn every_command_that_reads_a_project_takes_the_project_arg() {
        let mut root = declared();
        root.build();
        let mut found = Vec::new();
        commands(&root, "", &mut found);
        for name in NO_PROJECT {
            assert!(
                found.iter().any(|(command, _)| command == name),
                "NO_PROJECT names `{name}`, which is no command"
            );
        }
        let project = crate::project::ProjectArg::arg();
        let shown = |value: Option<&clap::builder::StyledStr>| value.map(ToString::to_string);
        for (name, command) in &found {
            let paths: Vec<&clap::Arg> = command
                .get_arguments()
                .filter(|argument| {
                    argument.get_id() == crate::project::ProjectArg::NAME
                        || argument.get_long() == Some(crate::project::ProjectArg::NAME)
                })
                .collect();
            if NO_PROJECT.contains(&name.as_str()) {
                assert!(
                    paths.is_empty(),
                    "`specforge {name}` reads no project but takes --path"
                );
                continue;
            }
            // A command with subcommands only dispatches; its leaves read. `settings`, `grants` and `extensions` also
            // list, and take --path for the listing (their subcommands conflict with the listing's flags).
            if command.has_subcommands()
                && !["settings", "grants", "extensions"].contains(&name.as_str())
            {
                assert!(
                    paths.is_empty(),
                    "`specforge {name}` dispatches but takes --path"
                );
                continue;
            }
            let [path] = paths.as_slice() else {
                panic!(
                    "`specforge {name}` reads a project and takes no --path (flatten ProjectArg, or list it in NO_PROJECT)"
                );
            };
            assert!(
                !path.is_positional(),
                "`specforge {name}` takes its project positionally"
            );
            assert_eq!(path.get_long(), project.get_long(), "`specforge {name}`");
            assert_eq!(
                shown(path.get_help()),
                shown(project.get_help()),
                "`specforge {name}`"
            );
            assert_eq!(
                path.get_default_values(),
                project.get_default_values(),
                "`specforge {name}`"
            );
        }
    }

    /// Every argument of `command` and of each subcommand under it.
    fn all_arguments(command: &clap::Command, found: &mut Vec<(String, clap::Arg)>) {
        for argument in command.get_arguments() {
            found.push((command.get_name().to_string(), argument.clone()));
        }
        for sub in command.get_subcommands() {
            all_arguments(sub, found);
        }
    }

    #[specforge_test_macros::test(requirement = "FEATURE-006")]
    fn every_json_output_is_asked_for_with_format() {
        let mut root = declared();
        root.build();
        let mut arguments = Vec::new();
        all_arguments(&root, &mut arguments);
        for (command, argument) in &arguments {
            assert_ne!(
                argument.get_long(),
                Some("json"),
                "`specforge {command}` takes --json"
            );
        }
        for name in ["analyze", "watch", "format", "new"] {
            let command = root.find_subcommand(name).expect("a core command");
            let format = command
                .get_arguments()
                .find(|argument| argument.get_id() == "format")
                .unwrap_or_else(|| panic!("`specforge {name}` takes --format"));
            let values: Vec<String> = format
                .get_possible_values()
                .iter()
                .map(|value| value.get_name().to_string())
                .collect();
            assert_eq!(values, ["human", "json"], "`specforge {name} --format`");
            let defaults: Vec<_> = format.get_default_values().iter().collect();
            assert_eq!(defaults, ["human"], "`specforge {name} --format` default");
        }
    }

    /// `specforge query --depth` defaults to the query operation's constant,
    /// the one `specforge.query`'s schema advertises.
    #[test]
    fn the_query_depth_default_is_the_operations() {
        let command = Cli::command();
        let query = command.find_subcommand("query").expect("a query command");
        let depth = query
            .get_arguments()
            .find(|argument| argument.get_id() == "depth")
            .expect("query takes --depth");
        let defaults: Vec<String> = depth
            .get_default_values()
            .iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            defaults,
            [specforge_ops::read::query::DEFAULT_DEPTH.to_string()]
        );
    }
}
