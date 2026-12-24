//! What an installed hook answers when its project cannot say what it declares (D-35(3)): `specforge.json` is missing or
//! refused, an extension it names did not load, or one that did had what may be this hook refused (D-36(4)). A hook that
//! denies on failure denies, and says why; one that allows on failure allows. A deny is given only where it stops an
//! action before it happens (D-36(5)): a tool call or a commit. Held at a `stop` the agent could never end, and at a
//! prompt the person could not ask for the repair, so those and every other event go through with the reason as
//! context. One call is let through: a write whose every path is the project's own `specforge.json`, the way out the
//! reason names. The host's line carries the hook's policy (`--on-failure`), since a route no extension that loaded
//! declares has no other: a line without one denies where a deny stops an action.

use std::path::Path;

use specforge_common::remedy::{printable, printable_lines};
use specforge_project::Environment;
use specforge_protocol_types::{Decision, HookEvent, OnFailure};

use super::{Outcome, facts, facts::Place, patch};
use crate::host::HostHookEvent;

/// The file a project says what it declares in.
const PROJECT_FILE: &str = "specforge.json";

/// Whether a deny of `event` stops an action before it happens: a tool call or a commit.
pub fn stops_an_action(event: HookEvent) -> bool {
    matches!(event, HookEvent::PreTool | HookEvent::PreCommit)
}

/// `policy` where a project cannot say what it declares: a deny only where it stops an action.
pub(super) fn narrowed(event: HookEvent, policy: OnFailure) -> OnFailure {
    match stops_an_action(event) {
        true => policy,
        false => OnFailure::Allow,
    }
}

/// The policy a host's line for `event` gives: the one `written` in it, else the safe one.
pub fn policy(event: HookEvent, written: Option<OnFailure>) -> OnFailure {
    written.unwrap_or_else(|| narrowed(event, OnFailure::Deny))
}

/// Why `env`'s project cannot say what it declares; `None` when it can.
pub(super) fn why(env: &Environment) -> Option<String> {
    if !env.config_found() {
        return Some(format!("{PROJECT_FILE} is missing"));
    }
    let said = |d: specforge_common::Diagnostic| match d.suggestion {
        Some(fix) => format!("{}: {} ({fix})", d.code, d.message),
        None => format!("{}: {}", d.code, d.message),
    };
    if let Some(problem) = env.config_problems().first() {
        return Some(said(problem.diagnostic()));
    }
    let failed = env.enabled().iter().find_map(|e| {
        let failure = e.failure.as_ref()?;
        Some(format!(
            "the extension '{}' did not load: {}",
            printable(&e.name),
            said(failure.diagnostic.clone())
        ))
    });
    failed.or_else(|| {
        // No runtime: nothing was loaded, and nothing says so.
        let none = !env.enabled().is_empty() && env.enabled().iter().all(|e| !e.loaded);
        none.then(|| "the project's extensions are not loaded".to_string())
    })
}

/// The answer of the hook routed `route`, installed with `policy`, to `event` at `root`, whose project has no
/// `specforge.json`.
pub fn missing(root: &Path, route: &str, policy: OnFailure, event: &HostHookEvent) -> Outcome {
    held(
        root,
        route,
        policy,
        event,
        &format!("{PROJECT_FILE} is missing"),
    )
}

/// The answer of a hook that cannot judge `event` because of `why`: `policy`'s, but for the way out and for an event no
/// deny stops, which goes through with the reason as context.
pub(super) fn held(
    root: &Path,
    route: &str,
    policy: OnFailure,
    event: &HostHookEvent,
    why: &str,
) -> Outcome {
    let mut outcome = Outcome {
        stderr: printable_lines(&format!("hook {route}: {why}\n")).into(),
        ..Outcome::default()
    };
    let file = root.join(PROJECT_FILE);
    if policy == OnFailure::Deny && !stops_an_action(event.event) {
        outcome.answer.context = Some(
            printable_lines(&format!(
                "hook {route} cannot judge this, so it is let through: {why}. Until that is fixed the hooks that deny on \
                 failure deny every tool call but a write of {} alone. Correct it there, or ask the person to.",
                file.display()
            ))
            .into(),
        );
    } else if policy == OnFailure::Deny && !mends(root, event) {
        outcome.answer.decision = Some(Decision::Deny);
        outcome.answer.reason = Some(
            printable_lines(&format!(
                "hook {route} cannot judge this, so it denies: {why}. Until that is fixed one call is let through: \
                 a write of {} alone. Correct it there, or ask the person to.",
                file.display()
            ))
            .into(),
        );
    }
    outcome
}

/// Whether `event` is a write whose every path is the project's own `specforge.json`, each followed link by link: a
/// file that is a link to another is not it.
fn mends(root: &Path, event: &HostHookEvent) -> bool {
    let Some(tool) = event
        .tool
        .as_ref()
        .filter(|tool| ["write", "edit"].contains(&tool.class.as_str()))
    else {
        return false;
    };
    let place = Place::of(event, root);
    // A patch with a marker this does not know may name a file no reading of it does (D-36(3)).
    let read = patch::texts_of(tool).into_iter().all(patch::is_known);
    let names = facts::path_names(tool);
    read && !names.is_empty()
        && names
            .iter()
            .all(|name| place.key(name).as_deref() == Some(PROJECT_FILE))
}
