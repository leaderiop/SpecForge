//! `specforge grants` (ADR 0335 D2): what the project's extensions may make the host do, and this machine's
//! approvals of it, kept in the user's consent store. `approve` and `revoke` change them; typing `approve` is the
//! consent, so nothing is asked.

use std::path::PathBuf;

use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal};
use crate::terminal::{Terminal, errln, outln};
use specforge_ops::OpError;
use specforge_ops::analysis::grants::{
    self, CapabilityRow, Change, GrantState, GrantsChange, GrantsListing, RootRow, StoreListing,
};
use specforge_ops::consent::UserConsent;
use specforge_ops::view::ProjectView;

// `specforge grants`'s command line: the listing, or `approve` and `revoke`.
#[derive(clap::Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(crate) struct Args {
    #[command(subcommand)]
    action: Option<Action>,

    #[command(flatten)]
    list: ListArgs,
}

#[derive(clap::Subcommand)]
enum Action {
    /// List each capability, its grant here and the project's named roots (the default)
    List(ListArgs),
    /// Approve an extension's scopes on this machine (every scope that needs it when none is named), a root, or name a
    /// root for every project (--root <name> --at <dir>)
    Approve(ApproveArgs),
    /// Revoke an extension's approvals (every scope when none is named), a root's, or the whole project's
    Revoke(RevokeArgs),
}

#[derive(clap::Args)]
struct ListArgs {
    #[command(flatten)]
    project: crate::project::ProjectArg,

    /// List every approval the consent store holds, for every project
    #[arg(long)]
    store: bool,

    #[command(flatten)]
    output: OutputArg,
}

#[derive(clap::Args)]
struct ApproveArgs {
    /// The extension, as `specforge grants` lists it
    #[arg(required_unless_present = "root")]
    extension: Option<String>,

    /// Its scopes, as `specforge grants` lists them
    scopes: Vec<String>,

    /// A named root of specforge.json outside the project, instead of an extension's scopes
    #[arg(long, value_name = "NAME", conflicts_with_all = ["extension", "scopes"])]
    root: Option<String>,

    /// Name --root on this machine at this directory, for every project's verbs: `~/` is the home, and it is made when
    /// missing. Never the home, what holds it or a filesystem root
    #[arg(long, value_name = "DIR", requires = "root")]
    at: Option<PathBuf>,

    #[command(flatten)]
    project: crate::project::ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

#[derive(clap::Args)]
struct RevokeArgs {
    /// The extension, as `specforge grants` lists it
    #[arg(required_unless_present_any = ["root", "whole"])]
    extension: Option<String>,

    /// Its scopes
    scopes: Vec<String>,

    /// A named root of specforge.json, instead of an extension's scopes
    #[arg(long, value_name = "NAME", conflicts_with_all = ["extension", "scopes", "whole"])]
    root: Option<String>,

    /// Every approval of this project
    #[arg(long = "project", id = "whole", conflicts_with_all = ["extension", "scopes"])]
    whole: bool,

    /// --root names a root of this machine (`approve --root <name> --at <dir>`), for every project
    #[arg(long, requires = "root")]
    machine: bool,

    #[command(flatten)]
    project: crate::project::ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl Args {
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        match self.action {
            None => self.list.run(terminal, ports),
            Some(Action::List(list)) => list.run(terminal, ports),
            Some(Action::Approve(a)) => {
                if let (Some(root), Some(at)) = (&a.root, &a.at) {
                    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                    return machine(terminal, &a.project, a.output.format, true, |consent| {
                        grants::approve_machine_root(consent, root, at, &cwd)
                    });
                }
                let which = match (&a.root, &a.extension) {
                    (Some(root), _) => Change::Root(root),
                    (None, Some(extension)) => Change::Scopes {
                        extension,
                        scopes: &a.scopes,
                    },
                    (None, None) => unreachable!("clap requires an extension or --root"),
                };
                change(terminal, ports, &a.project, a.output.format, which, true)
            }
            Some(Action::Revoke(a)) => {
                if let (true, Some(root)) = (a.machine, &a.root) {
                    return machine(terminal, &a.project, a.output.format, false, |consent| {
                        grants::revoke_machine_root(consent, root)
                    });
                }
                let which = match (&a.root, &a.extension, a.whole) {
                    (_, _, true) => Change::Project,
                    (Some(root), _, false) => Change::Root(root),
                    (None, Some(extension), false) => Change::Scopes {
                        extension,
                        scopes: &a.scopes,
                    },
                    (None, None, false) => {
                        unreachable!("clap requires an extension, --root or --project")
                    }
                };
                change(terminal, ports, &a.project, a.output.format, which, false)
            }
        }
    }
}

impl ListArgs {
    fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let format = self.output.format;
        let root = match self.project.root() {
            Ok(root) => root,
            Err(error) => return Refusal::of(format).report(terminal, &error),
        };
        let consent = UserConsent::at_root(&root);
        let store = consent.path().display().to_string();
        if self.store {
            return match grants::list_store(&consent) {
                Ok(listing) => {
                    match format {
                        OutputFormat::Json => terminal.json(&listing),
                        OutputFormat::Human => print_store(terminal, &store, &listing),
                    }
                    Exit::Passed
                }
                Err(error) => Refusal::of(format).report(terminal, &error),
            };
        }
        let project = crate::project::compile_at(&root, ports);
        match grants::list(&ProjectView::of(&project), &consent) {
            Ok(listing) => {
                match format {
                    OutputFormat::Json => terminal.json(&listing),
                    OutputFormat::Human => print_listing(terminal, &store, &listing),
                }
                Exit::Passed
            }
            Err(error) => Refusal::of(format).at(root.dir()).report(terminal, &error),
        }
    }
}

/// `approve` or `revoke` a machine root: no project is compiled, so it runs from any directory.
fn machine(
    terminal: &Terminal,
    project: &crate::project::ProjectArg,
    format: OutputFormat,
    approve: bool,
    change: impl FnOnce(&UserConsent) -> Result<GrantsChange, OpError>,
) -> Exit {
    let root = match project.root() {
        Ok(root) => root,
        Err(error) => return Refusal::of(format).report(terminal, &error),
    };
    let consent = UserConsent::at_root(&root);
    match change(&consent) {
        Ok(done) => report_change(terminal, &consent, format, &done, approve),
        Err(error) => Refusal::of(format).report(terminal, &error),
    }
}

/// `approve` or `revoke` `which` in the project at `project`.
fn change(
    terminal: &Terminal,
    ports: &specforge_effects::Ports,
    project: &crate::project::ProjectArg,
    format: OutputFormat,
    which: Change<'_>,
    approve: bool,
) -> Exit {
    let root = match project.root() {
        Ok(root) => root,
        Err(error) => return Refusal::of(format).report(terminal, &error),
    };
    let consent = UserConsent::at_root(&root);
    let compiled = crate::project::compile_at(&root, ports);
    let view = ProjectView::of(&compiled);
    let done = if approve {
        grants::approve(&view, &consent, which)
    } else {
        grants::revoke(&view, &consent, which)
    };
    let done = match done {
        Ok(done) => done,
        Err(error) => return Refusal::of(format).at(root.dir()).report(terminal, &error),
    };
    report_change(terminal, &consent, format, &done, approve)
}

fn report_change(
    terminal: &Terminal,
    consent: &UserConsent,
    format: OutputFormat,
    done: &GrantsChange,
    approve: bool,
) -> Exit {
    match format {
        OutputFormat::Json => terminal.json(done),
        OutputFormat::Human if done.changed.is_empty() => outln!(
            terminal,
            "Nothing to {}.",
            if approve { "approve" } else { "revoke" }
        ),
        OutputFormat::Human => {
            let verb = if approve { "Approved" } else { "Revoked" };
            for changed in &done.changed {
                outln!(terminal, "{verb} {changed}");
            }
            outln!(terminal, "in {}", consent.path().display());
        }
    }
    Exit::Passed
}

/// One capability's line: its scope name, what the ceiling leaves of it, its state here and whether a run here uses
/// it (`specforge grants`, `specforge doctor`).
pub(crate) fn capability_line(row: &CapabilityRow) -> String {
    let state = match (row.state, &row.approved_at) {
        (GrantState::NoneNeeded, _) => "needs no approval".to_string(),
        (GrantState::Approved, Some(at)) if !at.is_empty() => format!("approved {at}"),
        (GrantState::Approved, _) => "approved".to_string(),
        (GrantState::NotApproved, _) => "not approved".to_string(),
        (GrantState::NarrowedOut, _) => "narrowed out by specforge.json".to_string(),
    };
    let used = if row.in_use { ", in use" } else { "" };
    format!("{}  {}: {state}{used}", row.name, row.scope)
}

/// One named root's line.
pub(crate) fn root_line(root: &RootRow) -> String {
    let state = match (root.machine, root.inside, root.approved) {
        (true, _, true) => "(machine), every project's verbs reach it",
        (true, _, false) => {
            "(machine), not reached here: it no longer lands where it was approved, or a root here takes its name"
        }
        (false, true, _) => "inside the project",
        (false, false, true) => "outside the project, approved",
        (false, false, false) => "outside the project, not approved",
    };
    format!("{} {}: {state}", root.name, root.target)
}

fn print_listing(terminal: &Terminal, store: &str, listing: &GrantsListing) {
    for diagnostic in &listing.diagnostics.0 {
        errln!(
            terminal,
            "warning[{}]: {}",
            diagnostic.code,
            specforge_common::remedy::printable_lines(&diagnostic.message)
        );
        if let Some(suggestion) = &diagnostic.suggestion {
            errln!(
                terminal,
                "  {}",
                specforge_common::remedy::printable_lines(suggestion)
            );
        }
    }
    if listing.extensions.is_empty() {
        outln!(terminal, "No loaded extension declares a capability.");
    }
    for extension in &listing.extensions {
        outln!(
            terminal,
            "{} ({})",
            extension.extension,
            extension.provenance
        );
        for row in &extension.capabilities {
            outln!(terminal, "  {}", capability_line(row));
            outln!(terminal, "      {}", row.why);
            if !row.narrowed.is_empty() {
                outln!(terminal, "      narrowed: {}", row.narrowed.join("; "));
            }
        }
    }
    if !listing.roots.is_empty() {
        outln!(terminal, "Roots");
        for root in &listing.roots {
            outln!(terminal, "  {}", root_line(root));
        }
    }
    outln!(terminal, "Approvals are kept in {store}");
}

fn print_store(terminal: &Terminal, store: &str, listing: &StoreListing) {
    if listing.capabilities.is_empty()
        && listing.roots.is_empty()
        && listing.machine_roots.is_empty()
    {
        outln!(terminal, "{store} holds no approval.");
        return;
    }
    outln!(terminal, "{store}");
    for a in &listing.capabilities {
        outln!(
            terminal,
            "  {} {} {} ({}): {}, approved {}",
            a.project,
            a.extension,
            a.scope,
            a.provenance,
            a.granted,
            a.approved_at
        );
    }
    for a in &listing.roots {
        outln!(
            terminal,
            "  {} root {} {}, approved {}",
            a.project,
            a.root,
            a.target,
            a.approved_at
        );
    }
    for a in &listing.machine_roots {
        outln!(
            terminal,
            "  machine root {} {}, approved {}",
            a.root,
            a.target,
            a.approved_at
        );
    }
}
