//! `core.spec_guard` (ADR 0292, D-r33-10): the host's own hook, wired by every install on a host's write or edit of a
//! `.spec` file. The file as the write leaves it is judged like a hand edit: the project is compiled over that text
//! and compared with the project as it is. A computed value (E082), a harness value with no ledger line (E083) or a
//! person's own kind or field is denied, the reason naming the entity, the field and the tool refused; any other
//! error the edit adds is context, since an agent in the middle of an edit is often briefly wrong.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use specforge_common::remedy::printable_lines;
use specforge_common::{Diagnostic, Severity, codes};
use specforge_protocol_types::{Decision, HookEvent, OnFailure};

use super::{Outcome, facts, facts::Place, filter::Filter, patch};
use crate::authoring::apply::hand;
use crate::containment::Containment;
use crate::host::render::{SPEC_GUARD, SPEC_GUARD_PATHS, SPEC_GUARD_TOOLS};
use crate::host::{HookAnswer, HostHookEvent, ToolUse};
use crate::view::ProjectView;

/// `old` replaced by `new` in `text`: once, or everywhere with `all`; `None` where the host refuses the edit itself
/// (no match, or several without `all`). An empty `old` is the whole text of a file that has none, as Claude Code makes
/// a file by an edit; an `old` that is not there is looked for with typographic quotes read as the plain ones, as it does.
fn replaced(text: &str, old: &str, new: &str, all: bool) -> Option<String> {
    if old.is_empty() {
        return text.is_empty().then(|| new.to_string());
    }
    let plain = |text: &str| text.chars().map(patch::plain_mark).collect::<String>();
    let old = match text.contains(old) {
        true => old.to_string(),
        false => {
            // One character for one, so the place found in the plain text is the place in the file's.
            let (read, wanted) = (plain(text), plain(old));
            let at = read[..read.find(&wanted)?].chars().count();
            text.chars().skip(at).take(old.chars().count()).collect()
        }
    };
    let found = text.matches(&old).count();
    (found == 1 || all).then(|| text.replace(&old, new))
}

/// Each text the file may hold after the tool's write, given the `current` one (none: the file is not there): one for
/// each form the input has (a list of edits, an edit, a whole text), since which one the host reads is the host's to say.
fn after_texts(input: &Value, current: Option<&str>) -> Vec<String> {
    let current = current.unwrap_or_default();
    let edit = |text: &str, e: &Value| {
        replaced(
            text,
            e["old_string"].as_str()?,
            e["new_string"].as_str()?,
            e["replace_all"] == true || e["replace_all"] == "true",
        )
    };
    let edits = input["edits"]
        .as_array()
        .and_then(|edits| (edits.iter()).try_fold(current.to_string(), |text, e| edit(&text, e)));
    let whole = ["content", "contents", "text"].map(|key| input[key].as_str().map(str::to_string));
    edits
        .into_iter()
        .chain(edit(current, input))
        .chain(whole.into_iter().flatten())
        .collect()
}

/// What the tool's call may leave of the spec files under `root`, one for each way its input is read: what its patch
/// leaves, and what a write or an edit of the files it names does. A read that leaves nothing is the host's to refuse.
fn left(
    tool: &ToolUse,
    key: impl Fn(&str) -> Option<String>,
    read: impl Fn(&str) -> Option<String>,
) -> Vec<patch::Left> {
    let wanted = |key: &str| key.ends_with(".spec");
    let mut left: Vec<patch::Left> = patch::texts_of(tool)
        .into_iter()
        .flat_map(patch::readings)
        .filter_map(|changes| patch::after(&changes, &key, wanted, &read))
        .collect();
    for at in facts::named(&tool.input)
        .iter()
        .filter_map(|name| key(name))
    {
        if wanted(&at) {
            let texts = match tool.name.as_str() {
                // Cursor's tool, whose input is a path alone: what a patch's `*** Delete File:` leaves.
                "Delete" => vec![String::new()],
                _ => after_texts(&tool.input, read(&at).as_deref()),
            };
            left.extend(texts.into_iter().map(|text| patch::Left {
                texts: BTreeMap::from([(at.clone(), text)]),
                ..patch::Left::default()
            }));
        }
    }
    left.retain(|left| *left != patch::Left::default());
    left.dedup();
    left
}

/// The errors `after` reports that `before` did not, by code and message.
fn added(before: &[Diagnostic], after: &[Diagnostic]) -> Vec<Diagnostic> {
    after
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter(|d| {
            !before
                .iter()
                .any(|b| b.code == d.code && b.message == d.message)
        })
        .cloned()
        .collect()
}

/// Its answer to `event`. A project that cannot say what it declares (`unsaid`: why) cannot say which values are
/// computed or a person's, so a write of any spec file is denied (D-35(3)).
pub(super) fn run(view: &ProjectView<'_>, event: &HostHookEvent, unsaid: Option<&str>) -> Outcome {
    let root = view.env().root();
    let place = Place::of(event, root);
    let filter = Filter::new(
        HookEvent::PreTool,
        SPEC_GUARD_TOOLS.iter().map(|t| (*t).to_string()).collect(),
        &[SPEC_GUARD_PATHS.to_string()],
        root,
        unsaid.is_none().then(|| view.env().spec_root()),
    );
    let Some(tool) = event.tool.as_ref().filter(|_| filter.matches(event, root)) else {
        return Outcome::default();
    };
    if let Some(why) = unsaid {
        return super::unsaid::held(root, SPEC_GUARD, OnFailure::Deny, event, why);
    }
    // The worktree's own file where the event is in one, which no root of the project holds.
    let own = place.worktree.map(Containment::within);
    let read = |key: &str| {
        let held = |held: &Containment, base: &Path| {
            let bytes = held.resolve(&base.join(key)).ok()?.read_if_there().ok()??;
            Some(String::from_utf8_lossy(&bytes).into_owned())
        };
        (own.as_ref().zip(place.worktree))
            .and_then(|(own, worktree)| held(own, worktree))
            .or_else(|| held(view.containment(), root))
    };
    let left = left(tool, |name| place.key(name), read);
    if left.is_empty() {
        return Outcome::default();
    }
    let before = view.project().checked_diagnostics();
    let mut answer = HookAnswer::default();
    for left in left {
        let judged = judged(view, &before, &tool.name, &left);
        if judged.decision.is_some() {
            answer = judged;
            break;
        }
        answer.context = answer.context.or(judged.context);
    }
    Outcome {
        answer,
        called: false,
        ..Outcome::default()
    }
}

/// The answer to a call of the tool named `tool` that leaves the spec files as `left`; `before`, what the project reports
/// as it is.
fn judged(
    view: &ProjectView<'_>,
    before: &[Diagnostic],
    tool: &str,
    left: &patch::Left,
) -> HookAnswer {
    let after = view.project().edited(&left.texts);
    let mut denied: Vec<String> = (left.unread.iter())
        .map(|at| {
            format!(
                "{at} would hold the text of a file outside the project, which is not read; write its text instead"
            )
        })
        .collect();
    let new = added(before, &after.checked_diagnostics());
    for d in new
        .iter()
        .filter(|d| d.code == codes::E082.id() || d.code == codes::E083.id())
    {
        let hint = d
            .suggestion
            .as_deref()
            .unwrap_or("write it through its tool");
        denied.push(format!("{}: {hint}", d.message));
    }
    // A syntax error drops the file's entities from the compile: every person's own entity in it would read as removed.
    // An agent in the middle of an edit is often briefly wrong, so the comparison waits for a text that parses.
    let unparsed = new.iter().any(|d| d.code == codes::E001.id());
    if !unparsed {
        denied.extend(hand::human_changes(view, &ProjectView::of(&after)));
    }
    let mut answer = HookAnswer::default();
    if denied.is_empty() {
        let others: Vec<String> = new
            .iter()
            .map(|d| format!("{} {}", d.code, d.message))
            .collect();
        if !others.is_empty() {
            answer.context = Some(
                printable_lines(&format!(
                    "this write leaves {} error(s) in the project: {}",
                    others.len(),
                    others.join("; ")
                ))
                .into(),
            );
        }
    } else {
        answer.decision = Some(Decision::Deny);
        // It names the host's tool as the event gives it: through the display door.
        answer.reason = Some(
            printable_lines(&format!(
                "the {tool} tool may not write this: {}",
                denied.join("; ")
            ))
            .into(),
        );
    }
    answer
}
