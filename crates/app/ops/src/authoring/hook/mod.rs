//! `specforge hook` (ADR 0292): one hook run for a host event. The event is filtered, the facts a sandboxed guest
//! cannot read are computed, the hook's export is called within its time limit, a failure is answered by the hook's
//! policy, a plan it answers goes through the edit-plan step as `Origin::Hook`, and the answer is neutral: the
//! adapter writes it as the host expects.

mod facts;
mod filter;
pub mod human_guard;
mod judges;
pub mod patch;
pub mod spec_guard;
mod unsaid;

use specforge_common::remedy::{Data, Prose, printable_lines};
use specforge_protocol_types::{Decision, HookEvent, HookInput, HookTool, OnFailure, RawGraph};
use specforge_wasm::{ExtensionCalls, Hooked};

pub use facts::{Place, commit, named, path_facts, path_names, shell_words};
pub use filter::Filter;
pub use judges::together;
pub use unsaid::{cannot_say, missing, policy, stops_an_action};

use crate::Caller;
use crate::authoring::apply::{Origin, apply_plan};
use crate::host::render::on;
use crate::host::{HookAnswer, HostHookEvent};
use crate::view::ProjectView;

/// What running a hook came to.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub answer: HookAnswer,
    /// What the hook has to say to the one running it: a failure the policy let through, an unknown hook.
    pub stderr: String,
    /// Whether the hook's export was called.
    pub called: bool,
    /// The project declares no such hook, and nothing says it may ([`together`] hears the other projects then).
    pub unknown: bool,
    /// The sources a plan the hook answered changed, from the project root.
    pub changed: Vec<String>,
}

/// `spec_root`, relative to the project's `root` with `/` (empty: the root itself).
fn spec_root_from(root: &std::path::Path, spec_root: &std::path::Path) -> String {
    let rel = specforge_common::ProjectPath::of(root, spec_root).into_string();
    let rel = rel.trim_matches('/').trim_start_matches("./");
    if rel == "." {
        String::new()
    } else {
        rel.to_string()
    }
}

/// Run the hook routed `route` (`<short>.<id>`), installed with the policy `installed`, for `event` over the project
/// `view` reads. A project that cannot say what it declares answers by policy (D-35(3)): the host's own guards deny, a
/// route no extension that loaded declares answers by the one it was installed with, and a hook that denies on failure
/// denies while `specforge.json` is refused, since its settings are not read. A hook whose own extension loaded judges
/// as it does, whatever another extension's failure.
pub fn run(
    view: &ProjectView<'_>,
    route: &str,
    installed: OnFailure,
    event: &HostHookEvent,
    caller: Caller<'_>,
) -> Outcome {
    let unsaid = crate::extension::undeclared(view.env());
    if route == crate::host::render::SPEC_GUARD {
        return spec_guard::run(view, event, unsaid.as_deref());
    }
    if route == human_guard::HUMAN_GUARD {
        return human_guard::run(view, event, unsaid.as_deref());
    }
    let build = view.registries();
    let Some(hook) = build.hook(route) else {
        // One that a loaded extension may still mean to declare is no route removed on purpose (D-36(4)).
        if let Some(why) = unsaid.or_else(|| build.refused_hook(route)) {
            return unsaid::held(view.env().root(), route, installed, event, &why);
        }
        return Outcome {
            unknown: true,
            stderr: format!(
                "unknown_hook: no hook '{route}' is declared by the project's extensions; run install again\n"
            ),
            ..Outcome::default()
        };
    };
    let (extension, declared) = (hook.extension, hook.item);
    let root = view.env().root();
    let place = Place::of(event, root);
    let cwd = place.cwd;
    // A stale install: the host reads the hook's line, which carries the host it was installed for (ADR 0322).
    if !declared.hosts.is_empty() && !declared.hosts.contains(&event.host) {
        return Outcome::default();
    }
    // What a refused `specforge.json` says of a setting or of the spec root is a default, not the project's word.
    let refused = unsaid.filter(|_| !view.env().config_problems().is_empty());
    let filter = Filter::new(
        declared.event,
        declared.tools.clone(),
        &declared.paths,
        root,
        refused.is_none().then(|| view.env().spec_root()),
    );
    if !filter.matches(event, root) {
        return Outcome::default();
    }
    if declared.on_failure == OnFailure::Deny
        && let Some(why) = &refused
    {
        return unsaid::held(root, route, OnFailure::Deny, event, why);
    }
    if !on(view, extension, &declared.when) {
        return Outcome::default();
    }

    let spec = spec_root_from(root, view.env().spec_root());
    let served = crate::extension::inputs::Serve::new(view, extension, &declared.inputs);
    // The `git` input, collected only while its `when` setting is on (ADR 0320).
    let git = specforge_protocol_types::Inputs(&declared.inputs)
        .git()
        .filter(|git| {
            git.when
                .is_none_or(|s| on(view, extension, &[s.to_string()]))
        });
    let history = git.and_then(|_| view.env().git());
    let roots = match &history {
        Some(_) => view.env().roots().landed(),
        None => Vec::new(),
    };
    // git's input, or why git could not be asked: the hook is told so in a notice, never left to guess
    let (git_facts, git_unread) = match history
        .as_ref()
        .map(|h| facts::git(&**h, cwd, &roots, git.is_some_and(|git| git.status)))
    {
        Some(Ok(facts)) => (facts, None),
        Some(Err(why)) => (None, Some(why)),
        None => (None, None),
    };
    let tool = event.tool.as_ref();
    // a subagent's input carries the parent's session: it neither reads nor writes it (upstream #6360)
    let session = event.session.as_deref().filter(|_| !event.subagent);
    let at = crate::extension::command::instant();
    let input = HookInput::<RawGraph> {
        event: declared.event,
        host: event.host.clone(),
        cwd: cwd.display().to_string(),
        today: crate::extension::command::today_of(at),
        now: crate::extension::command::now_of(at),
        session: session.map(str::to_string),
        tool: tool.map(|t| HookTool {
            class: t.class.clone(),
            name: t.name.clone(),
            input: t.input.clone(),
        }),
        paths: {
            let mut paths = match (tool, &event.file) {
                (Some(t), _) => {
                    let content = t.input["content"].as_str();
                    facts::path_facts(place, &spec, facts::path_names(t), content)
                }
                (None, Some(file)) => facts::path_facts(place, &spec, vec![file.clone()], None),
                (None, None) => Vec::new(),
            };
            if let Some(history) = &history {
                for fact in paths.iter_mut().filter(|f| !f.in_project) {
                    facts::outside_git(&**history, fact, &roots);
                }
            }
            paths
        },
        git: git_facts,
        change: event.change.clone(),
        other_settings: served.other_settings(),
        shell: tool
            .filter(|t| t.class == "shell")
            .and_then(|t| facts::shell_words(&t.input)),
        commands: tool
            .filter(|t| t.class == "shell")
            .map(|t| facts::shell_commands(&t.input))
            .unwrap_or_default(),
        commit: (declared.event == specforge_protocol_types::HookEvent::PreCommit)
            .then(|| tool.and_then(|t| facts::commit(&t.input)))
            .flatten(),
        prompt: event.prompt.clone(),
        response: event.response.clone(),
        status: event.status.clone(),
        graph: served.graph(),
        revisions: if declared.writes {
            crate::revision::of_project(view.project())
        } else {
            Default::default()
        },
        state: served.state(session),
    };
    let called = view.runtime().map(|runtime| {
        ExtensionCalls::new(runtime.as_ref()).run_hook(
            extension,
            &declared.export,
            &input,
            declared.timeout_ms,
        )
    });
    let output = match called {
        Some(Ok(output)) => output,
        Some(Err(error)) => {
            return failed(
                declared.on_failure,
                &crate::host::render::call_failed(&error).message,
                route,
            );
        }
        None => {
            return failed(
                declared.on_failure,
                &format!(
                    "{}: the project's extensions are not loaded",
                    specforge_common::codes::E028.id()
                ),
                route,
            );
        }
    };
    let mut output = output;
    let patch = output.state.take();
    let mut outcome = Outcome {
        called: true,
        ..Outcome::default()
    };
    apply(
        view,
        route,
        extension,
        declared.event,
        declared.writes,
        output,
        caller,
        &mut outcome,
    );
    if let Some(why) = git_unread {
        noted(
            &mut outcome,
            format!("hook {route}: no git input, git cannot be asked: {why}"),
        );
    }
    // After the plan: a patch the cap refuses is a notice, the answer stands. A subagent's session half is dropped,
    // so no notice says it was refused: it would write the parent's session (upstream #6360); its project half stands.
    let patch = patch.map(|mut patch| {
        if event.subagent {
            patch.session = None;
        }
        patch
    });
    if let Some(patch) = patch
        && let Err(refusal) = crate::host::state::apply(view, extension, session, &patch)
    {
        noted(&mut outcome, format!("hook {route}: {}", refusal.message));
    }
    outcome
}

/// `note` added to `outcome`'s notice, a line of its own, written through the display door: it may quote a guest's
/// text (D-32(1)).
fn noted(outcome: &mut Outcome, note: String) {
    let note = String::from(printable_lines(&note));
    outcome.answer.notice = Some(match outcome.answer.notice.take() {
        Some(old) => format!("{old}\n{note}"),
        None => note,
    });
}

/// The answer for an event that could not be read (over the size limit, not the host's JSON): the policy of the hook
/// routed `route`, as for a hook that trapped. The spec guard denies; a route the project does not declare cannot be
/// known to object and allows, unless the project cannot say what it declares, or refused what may be it: then the policy
/// it was `installed` with answers, and denies `event` only where that stops an action (D-36(5)).
pub fn unreadable(
    view: &ProjectView<'_>,
    route: &str,
    installed: OnFailure,
    event: HookEvent,
    why: &str,
) -> Outcome {
    let build = view.registries();
    let unsaid = crate::extension::undeclared(view.env());
    // What the project says of the hook stands; what it cannot say is the line's word, where a deny stops an action.
    let told = unsaid.is_none() || view.env().config_problems().is_empty();
    let policy = if route == crate::host::render::SPEC_GUARD || route == human_guard::HUMAN_GUARD {
        OnFailure::Deny
    } else {
        match build.hook(route) {
            Some(hook) if told => hook.item.on_failure,
            Some(hook) => unsaid::narrowed(event, hook.item.on_failure),
            None if unsaid.is_some() || build.refused_hook(route).is_some() => {
                unsaid::narrowed(event, installed)
            }
            None => OnFailure::Allow,
        }
    };
    failed(
        policy,
        &format!("the host's event is unreadable: {why}"),
        route,
    )
}

/// The policy of a hook that did not answer.
fn failed(policy: OnFailure, message: &str, route: &str) -> Outcome {
    let code = specforge_common::codes::E028.id();
    let text = if message.starts_with(code) {
        message.to_string()
    } else {
        format!("{code}: {message}")
    };
    let mut outcome = Outcome {
        called: true,
        stderr: format!("hook {route}: {text}\n"),
        ..Outcome::default()
    };
    if policy == OnFailure::Deny {
        outcome.answer.decision = Some(Decision::Deny);
        // Why the call failed may quote the guest's own text: through the display door (D-32(1)).
        outcome.answer.reason =
            Some(printable_lines(&format!("hook {route} failed: {text}")).into());
    }
    outcome
}

/// `output` as the neutral answer, its plan applied first. Its words are prose a host hands its model or the person:
/// written through the display door, with their lines but the one-line status line (D-31).
#[allow(
    clippy::too_many_arguments,
    reason = "one call site; a struct would only rename them"
)]
fn apply(
    view: &ProjectView<'_>,
    route: &str,
    extension: &str,
    event: specforge_protocol_types::HookEvent,
    writes: bool,
    output: Hooked,
    caller: Caller<'_>,
    outcome: &mut Outcome,
) {
    let lines = |prose: Option<Prose>| prose.map(|p| String::from(p.printable_lines()));
    let answer = &mut outcome.answer;
    answer.decision = output.decision;
    answer.reason = lines(output.reason);
    answer.context = lines(output.context);
    answer.notice = lines(output.notice);
    answer.statusline = output.statusline.map(|p| String::from(p.printable()));
    let Some(plan) = output.plan else {
        return;
    };
    if !writes {
        outcome.stderr.push_str(&format!(
            "hook {route} answered a plan but declares no writes: ignored\n"
        ));
        return;
    }
    let origin = Origin::Hook {
        extension: extension.to_string(),
    };
    match apply_plan(view, &plan, &origin, false, caller) {
        Ok(edited) => {
            // The sources the plan changed; the ledger line a harness value adds is the host's, not the plan's.
            outcome.changed = edited
                .report
                .affected_files
                .into_iter()
                .filter(|f| f.ends_with(".spec"))
                .map(Data::into_inner)
                .collect();
        }
        Err(refusal) => {
            // A refusal quotes the plan's entity, file or field name, a guest's text: through the display door
            // (D-32(1)).
            let text = String::from(printable_lines(&format!(
                "hook {route}: its plan was refused: {}",
                refusal.error.message
            )));
            if matches!(
                event,
                specforge_protocol_types::HookEvent::PreTool
                    | specforge_protocol_types::HookEvent::PreCommit
            ) {
                answer.decision = Some(Decision::Deny);
                answer.reason = Some(text);
            } else {
                answer.notice = Some(text);
            }
        }
    }
}
