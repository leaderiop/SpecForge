//! What a plan may not write (ADR 0289): checked per operation before anything is planned, so the refusal names the
//! operation and not a later E080. A computed value and a context record (ADR 0356) are never written by an edit; a
//! harness value only by the extension that declares the field or one that names it a peer; `verdict` is no field. An
//! existing human-only entity is not edited, and an entity holding a person's value is not deleted (ADR 0298). A
//! collected entity, a fact, is written by no edit, whoever asks (ADR 0327).

use super::{
    COLLECTED, COMPUTED_FIELD, CONTEXT_FIELD, HARNESS_FIELD, HUMAN_ONLY, Op, Origin, Surface,
    invalid,
};
use crate::OpError;
use crate::OpErrorKind;
use crate::authoring::edit::{Edit, Input, Step};
use crate::view::ProjectView;
use specforge_graph::{FieldForm, Found};
use specforge_parser::{FieldMap, FieldValue};
use specforge_protocol_types::FieldWriter;
use std::collections::BTreeMap;

/// The first part of a field path: before its first `.` or `[`.
fn top(path: &str) -> &str {
    path.split(['.', '[']).next().unwrap_or(path)
}

/// Where the kinds of entities are: as the project has them and as the plan's creates and renames leave them.
struct Kinds<'v> {
    view: &'v ProjectView<'v>,
    made: BTreeMap<String, String>,
    /// Each id a rename of the plan took, to the id it had before.
    renamed: BTreeMap<String, String>,
}

impl Kinds<'_> {
    /// `id` as the project before the plan names it: the id a rename of the plan took is the entity's earlier one.
    fn original(&self, id: &str) -> String {
        let mut id = id;
        // A chain of renames ends: each step took an id from an earlier one (bounded for safety).
        for _ in 0..=self.renamed.len() {
            match self.renamed.get(id) {
                Some(from) => id = from,
                None => break,
            }
        }
        id.to_string()
    }

    fn of(&self, id: &str) -> Option<String> {
        if let Some(kind) = self.made.get(id) {
            return Some(kind.clone());
        }
        let scopes = self.view.graph().scopes();
        match scopes.find(id) {
            Found::One(path) => scopes.kind(path.as_str()).map(|k| k.to_string()),
            _ => None,
        }
    }
}

/// `ops` over the project `view` reads, asked by `origin`. `plan` is the operations' numbers' source: a typed edit
/// of a core surface has none, and the refusal then names no number.
pub(crate) fn check(
    view: &ProjectView<'_>,
    origin: &Origin,
    ops: &[Op],
    plan: bool,
) -> Result<(), OpError> {
    let mut kinds = Kinds {
        view,
        made: BTreeMap::new(),
        renamed: BTreeMap::new(),
    };
    for op in ops {
        match &op.step {
            Step::Edit(edit) => edit_flags(view, origin, &mut kinds, op.number, plan, edit)?,
            // A verdict is checked by the judged rules before it is a step.
            Step::Verdict(_) => {}
            Step::Rename { entity, to } => {
                if let Some(kind) = kinds.of(entity) {
                    let original = kinds.original(entity);
                    // The facts that name it are the rename plan's to rewrite in their source (ADR 0346 D7).
                    collected(view, op.number, plan, &kind, Some(&original))?;
                    human_kind(view, origin, op.number, plan, &kind)?;
                    human_referrers(view, origin, op.number, plan, &kinds.original(entity))?;
                    let from = kinds.original(entity);
                    kinds.renamed.insert(to.clone(), from);
                    kinds.made.insert(to.clone(), kind);
                }
            }
        }
    }
    Ok(())
}

/// A verdict is a write to its entity and to the fields its rule binds: the same flags as any other write.
pub(crate) fn verdict(
    view: &ProjectView<'_>,
    origin: &Origin,
    step: &super::VerdictStep,
) -> Result<(), OpError> {
    let kinds = Kinds {
        view,
        made: BTreeMap::new(),
        renamed: BTreeMap::new(),
    };
    let Some(kind) = kinds.of(&step.entity) else {
        return Ok(());
    };
    collected(view, step.number, true, &kind, Some(&step.entity))?;
    human_kind(view, origin, step.number, true, &kind)?;
    for field in step.member.values.keys() {
        write(view, origin, step.number, true, &kind, field, None)?;
    }
    Ok(())
}

fn edit_flags(
    view: &ProjectView<'_>,
    origin: &Origin,
    kinds: &mut Kinds<'_>,
    number: usize,
    plan: bool,
    edit: &Edit,
) -> Result<(), OpError> {
    // A fact is written by its collector alone, whoever asks (ADR 0327).
    if let Edit::Create { kind, .. } = edit {
        collected(view, number, plan, kind, None)?;
    } else if let Some(id) = edit.entity_id()
        && let Some(kind) = kinds.of(id)
    {
        collected(view, number, plan, &kind, Some(&kinds.original(id)))?;
    }
    match edit {
        Edit::Create {
            kind, id, fields, ..
        } => {
            human_kind(view, origin, number, plan, kind)?;
            for (field, value) in fields {
                write(view, origin, number, plan, kind, field, Some(value))?;
            }
            kinds.renamed.remove(id);
            kinds.made.insert(id.clone(), kind.clone());
            Ok(())
        }
        Edit::Set {
            entity_id,
            field,
            value,
            ..
        } => match kinds.of(entity_id) {
            Some(kind) => human_kind(view, origin, number, plan, &kind)
                .and_then(|()| write(view, origin, number, plan, &kind, field, Some(value)))
                .and_then(|()| {
                    dropped(
                        view,
                        origin,
                        number,
                        plan,
                        &kind,
                        kinds.original(entity_id),
                        field,
                        None,
                    )
                }),
            None => Ok(()),
        },
        Edit::Append {
            entity_id,
            field,
            value,
        } => match kinds.of(entity_id) {
            Some(kind) => human_kind(view, origin, number, plan, &kind)
                .and_then(|()| write(view, origin, number, plan, &kind, field, Some(value))),
            None => Ok(()),
        },
        Edit::Unset {
            entity_id, field, ..
        } => drop_edit(view, origin, kinds, number, plan, entity_id, field, None),
        Edit::Remove {
            entity_id,
            field,
            index,
        } => drop_edit(
            view,
            origin,
            kinds,
            number,
            plan,
            entity_id,
            field,
            Some(*index),
        ),
        Edit::Link {
            entity_id, field, ..
        }
        | Edit::Unlink {
            entity_id, field, ..
        } => match kinds.of(entity_id) {
            Some(kind) => human_kind(view, origin, number, plan, &kind)
                .and_then(|()| write(view, origin, number, plan, &kind, field, None)),
            None => Ok(()),
        },
        Edit::Retitle { entity_id, .. }
        | Edit::AddVerify { entity_id, .. }
        | Edit::RemoveVerify { entity_id, .. }
        | Edit::Delete { entity_id, .. } => match kinds.of(entity_id) {
            Some(kind) => human_kind(view, origin, number, plan, &kind),
            None => Ok(()),
        }
        .and_then(|()| match edit {
            Edit::Delete {
                entity_id,
                unlink_references,
            } => {
                let original = kinds.original(entity_id);
                human_held(view, origin, number, plan, kinds.of(entity_id), &original)?;
                // The references it removes are writes to the entities that hold them.
                if *unlink_references {
                    collected_referrers(view, number, plan, &original)?;
                    human_referrers(view, origin, number, plan, &original)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }),
    }
}

/// An unset or remove of `field`: a write like any other, and a drop of what the entity holds there.
#[allow(
    clippy::too_many_arguments,
    reason = "the check carries the write's whole context"
)]
fn drop_edit(
    view: &ProjectView<'_>,
    origin: &Origin,
    kinds: &Kinds<'_>,
    number: usize,
    plan: bool,
    entity_id: &str,
    field: &str,
    index: Option<usize>,
) -> Result<(), OpError> {
    let Some(kind) = kinds.of(entity_id) else {
        return Ok(());
    };
    human_kind(view, origin, number, plan, &kind)?;
    write(view, origin, number, plan, &kind, field, None)?;
    dropped(
        view,
        origin,
        number,
        plan,
        &kind,
        kinds.original(entity_id),
        field,
        index,
    )
}

/// Whether `origin` is an agent's: an extension, MCP, or the command line with nobody at a terminal. The editor's own
/// edits and a person at a terminal are not.
pub(crate) fn agent_facing(origin: &Origin) -> bool {
    match origin {
        Origin::Command { .. } | Origin::Collector { .. } | Origin::Hook { .. } => true,
        Origin::Core { surface } => match surface {
            Surface::Mcp => true,
            Surface::Cli { interactive } => !interactive,
            Surface::Lsp => false,
        },
    }
}

/// A write to an entity of `kind`, refused when the kind is human-only and `origin` an agent's.
fn human_kind(
    view: &ProjectView<'_>,
    origin: &Origin,
    number: usize,
    plan: bool,
    kind: &str,
) -> Result<(), OpError> {
    let human = view
        .registries()
        .kinds()
        .get(kind)
        .is_some_and(|entry| entry.is_human_only());
    if human && agent_facing(origin) {
        return Err(human_only(
            number,
            plan,
            format!("{kind} entities are written by a person"),
        ));
    }
    Ok(())
}

fn human_only(number: usize, plan: bool, what: String) -> OpError {
    let at = if plan {
        format!("operation {number}: ")
    } else {
        String::new()
    };
    let error = OpError::new(
        OpErrorKind::PermissionDenied,
        HUMAN_ONLY,
        format!("{at}{what}, in the editor or by hand, not through an agent's write"),
    )
    .with_suggestion("write it in your editor");
    if plan {
        error.with_data(&serde_json::json!({"op": number}))
    } else {
        error
    }
}

/// A write of `field` (a path) of an entity of `kind`, asked by `origin`.
fn write(
    view: &ProjectView<'_>,
    origin: &Origin,
    number: usize,
    plan: bool,
    kind: &str,
    field: &str,
    value: Option<&Input>,
) -> Result<(), OpError> {
    let registries = view.registries();
    let name = top(field);
    let Some(entry) = registries.fields().get(kind, name) else {
        // `verdict` is written only by `set_verdict`: no field of a kind that declares none.
        if name == "verdict" && plan {
            return Err(invalid(
                number,
                format!("'verdict' is no field of {kind}: only set_verdict writes a verdict"),
            ));
        }
        return Ok(());
    };
    // The writer of the field, else of the innermost member the path names.
    let mut form = entry.form();
    let mut writer = form.writer();
    for key in field[name.len()..]
        .split(['.', '['])
        .filter(|s| !s.is_empty() && !s.ends_with(']'))
    {
        if let Some(member) = form.members().and_then(|m| m.get(key)) {
            form = member;
            writer = writer.or(form.writer());
        }
    }
    let source = entry.source_extension();
    enforce(view, origin, number, plan, kind, field, source, writer)?;
    match value {
        Some(value) => within(
            view, origin, number, plan, kind, field, source, form, writer, value,
        ),
        None => Ok(()),
    }
}

/// The members `value` writes inside `form` (a block or block list), each checked as a path to it would be.
#[allow(
    clippy::too_many_arguments,
    reason = "the walk carries the write's whole context"
)]
fn within(
    view: &ProjectView<'_>,
    origin: &Origin,
    number: usize,
    plan: bool,
    kind: &str,
    label: &str,
    source: &str,
    form: &FieldForm,
    inherited: Option<FieldWriter>,
    value: &Input,
) -> Result<(), OpError> {
    let Some(members) = form.members() else {
        return Ok(());
    };
    let items: Vec<Vec<(&str, Option<&Input>)>> = match value {
        Input::Entries(map) => vec![map.keys().map(|k| (k.as_str(), None)).collect()],
        Input::Block(map) => vec![map.iter().map(|(k, v)| (k.as_str(), Some(v))).collect()],
        Input::Blocks(list) => list
            .iter()
            .map(|map| map.iter().map(|(k, v)| (k.as_str(), Some(v))).collect())
            .collect(),
        _ => return Ok(()),
    };
    for item in items {
        for (key, nested) in item {
            let Some(member) = members.get(key) else {
                continue;
            };
            let label = format!("{label}.{key}");
            let writer = inherited.or(member.writer());
            enforce(view, origin, number, plan, kind, &label, source, writer)?;
            if let Some(nested) = nested {
                within(
                    view, origin, number, plan, kind, &label, source, member, writer, nested,
                )?;
            }
        }
    }
    Ok(())
}

/// A write of `field` refused by its `writer`, when `origin` may not write it.
#[allow(
    clippy::too_many_arguments,
    reason = "the refusal names the write's whole context"
)]
fn enforce(
    view: &ProjectView<'_>,
    origin: &Origin,
    number: usize,
    plan: bool,
    kind: &str,
    field: &str,
    source: &str,
    writer: Option<FieldWriter>,
) -> Result<(), OpError> {
    let at = if plan {
        format!("operation {number}: ")
    } else {
        String::new()
    };
    match writer {
        Some(FieldWriter::Computed) => Err(refuse(
            OpErrorKind::InvalidInput,
            COMPUTED_FIELD,
            number,
            plan,
            format!(
                "{at}'{field}' of {kind} is computed by a pass of {source} and is never written"
            ),
        )),
        Some(FieldWriter::Context) => Err(refuse(
            OpErrorKind::InvalidInput,
            CONTEXT_FIELD,
            number,
            plan,
            format!(
                "{at}'{field}' of {kind} is a context record, written by the host's record of its route: run \
                 `specforge context <route> <subject> --record <entity>`"
            ),
        )),
        Some(FieldWriter::Harness) if !may_write_harness(view, origin, source) => Err(refuse(
            OpErrorKind::InvalidInput,
            HARNESS_FIELD,
            number,
            plan,
            format!(
                "{at}'{field}' of {kind} is set by a command or collector of {source} (or of an extension that names it a peer), recorded in specforge-harness"
            ),
        )),
        Some(FieldWriter::Human) if agent_facing(origin) => Err(human_only(
            number,
            plan,
            format!("'{field}' of {kind} is written by a person"),
        )),
        _ => Ok(()),
    }
}

/// A delete of the entity `id` of `kind`, refused when it holds a value whose writer is human and `origin` is an
/// agent's: a written field whose writer is human, or a written block or block-list item with such a member. Computed
/// and harness values are not checked (an extension deletes its own records).
fn human_held(
    view: &ProjectView<'_>,
    origin: &Origin,
    number: usize,
    plan: bool,
    kind: Option<String>,
    id: &str,
) -> Result<(), OpError> {
    let Some(kind) = kind.filter(|_| agent_facing(origin)) else {
        return Ok(());
    };
    let Found::One(path) = view.graph().scopes().find(id) else {
        return Ok(());
    };
    let Some(node) = view.graph().node(path.as_str()) else {
        return Ok(());
    };
    let fields = view.registries().fields();
    let held = node.fields.entries().iter().find_map(|entry| {
        let form = fields.get(&kind, entry.key.as_str())?.form();
        held_in(form, form.writer(), &entry.value)
            .map(|inside| format!("{}{inside}", entry.key.as_str()))
    });
    match held {
        Some(at) => Err(human_only(
            number,
            plan,
            format!("'{at}' of {kind} '{id}' was written by a person"),
        )),
        None => Ok(()),
    }
}

/// A write that takes away what the entity `id` holds at `field` (an unset, a remove of the item at `index`, a set
/// that replaces it), refused when that is a person's value: dropping it first would let a delete through.
#[allow(
    clippy::too_many_arguments,
    reason = "the check carries the write's whole context"
)]
fn dropped(
    view: &ProjectView<'_>,
    origin: &Origin,
    number: usize,
    plan: bool,
    kind: &str,
    id: String,
    field: &str,
    index: Option<usize>,
) -> Result<(), OpError> {
    if !agent_facing(origin) {
        return Ok(());
    }
    let Found::One(path) = view.graph().scopes().find(&id) else {
        return Ok(());
    };
    let Some(node) = view.graph().node(path.as_str()) else {
        return Ok(());
    };
    let name = top(field);
    let (Some(entry), Some(declared)) = (
        node.fields.entry(name),
        view.registries().fields().get(kind, name),
    ) else {
        return Ok(());
    };
    let held = at_path(
        declared.form(),
        declared.form().writer(),
        &entry.value,
        &field[name.len()..],
        index,
    );
    match held {
        Some(inside) => Err(human_only(
            number,
            plan,
            format!("'{field}{inside}' of {kind} '{id}' was written by a person"),
        )),
        None => Ok(()),
    }
}

/// [`held_in`] over what `value` holds at `rest` (the `.member` and `[i]` steps after its field), or over its item
/// `index` when given.
fn at_path(
    form: &FieldForm,
    writer: Option<FieldWriter>,
    value: &FieldValue,
    rest: &str,
    index: Option<usize>,
) -> Option<String> {
    if rest.is_empty() {
        return match (index, value) {
            (Some(i), FieldValue::Blocks(items)) => {
                let item = FieldValue::Block(items.get(i)?.fields.clone());
                held_in(form, writer, &item)
            }
            (Some(_), _) => None,
            (None, _) => held_in(form, writer, value),
        };
    }
    if let Some(after) = rest.strip_prefix('.') {
        let key = after.split(['.', '[']).next()?;
        let FieldValue::Block(map) = value else {
            return None;
        };
        let member = form.members()?.get(key)?;
        return at_path(
            member,
            writer.or(member.writer()),
            map.get(key)?,
            &after[key.len()..],
            index,
        );
    }
    let (digits, tail) = rest.strip_prefix('[')?.split_once(']')?;
    let FieldValue::Blocks(items) = value else {
        return None;
    };
    let item = FieldValue::Block(items.get(digits.parse::<usize>().ok()?)?.fields.clone());
    at_path(form, writer, &item, tail, index)
}

/// The path inside `value` (empty for `value` itself) of a written member whose effective `writer` is human.
fn held_in(form: &FieldForm, writer: Option<FieldWriter>, value: &FieldValue) -> Option<String> {
    if writer == Some(FieldWriter::Human) {
        return Some(String::new());
    }
    let members = form.members()?;
    let maps: Vec<&FieldMap> = match value {
        FieldValue::Block(map) => vec![map],
        FieldValue::Blocks(items) => items.iter().map(|item| &item.fields).collect(),
        _ => return None,
    };
    maps.into_iter()
        .flat_map(FieldMap::entries)
        .find_map(|entry| {
            let member = members.get(entry.key.as_str())?;
            held_in(member, writer.or(member.writer()), &entry.value)
                .map(|inside| format!(".{}{inside}", entry.key.as_str()))
        })
}

/// A delete that unlinks references, or a rename, rewrites the fields of the entities that name `id`: refused when one
/// is a human-only kind or a human-only field and `origin` an agent's, so a person's entity is never changed as a side
/// effect.
fn human_referrers(
    view: &ProjectView<'_>,
    origin: &Origin,
    number: usize,
    plan: bool,
    id: &str,
) -> Result<(), OpError> {
    if !agent_facing(origin) {
        return Ok(());
    }
    let scopes = view.graph().scopes();
    let Found::One(path) = scopes.find(id) else {
        return Ok(());
    };
    for edge in view.graph().edges_to(path.as_str()) {
        let Some(kind) = scopes.kind(edge.source.as_str()).map(|k| k.to_string()) else {
            continue;
        };
        let human_field = view
            .registries()
            .fields()
            .get(&kind, top(edge.label.as_str()))
            .is_some_and(|entry| entry.form().writer() == Some(FieldWriter::Human));
        let human_kind = view
            .registries()
            .kinds()
            .get(&kind)
            .is_some_and(|entry| entry.is_human_only());
        if human_kind || human_field {
            return Err(human_only(
                number,
                plan,
                format!(
                    "{id} is named by '{}' of {}, a {kind} written by a person, which this change would rewrite",
                    edge.label, edge.source
                ),
            ));
        }
    }
    Ok(())
}

/// A write of the entity `id` of `kind` (a create when `None`), refused for every caller when the kind is collected:
/// its entities are facts only `specforge collect` writes (ADR 0327).
fn collected(
    view: &ProjectView<'_>,
    number: usize,
    plan: bool,
    kind: &str,
    id: Option<&str>,
) -> Result<(), OpError> {
    if !view.registries().kinds().is_collected(kind) {
        return Ok(());
    }
    let what = match id {
        None => {
            format!("{kind} entities are facts a collector writes: `specforge collect` gives them")
        }
        Some(id) => {
            let file = match view.graph().scopes().find(id) {
                Found::One(path) => view
                    .graph()
                    .node(path.as_str())
                    .map(|n| n.source_span.file.to_string()),
                _ => None,
            };
            let by = match file.as_deref().and_then(specforge_common::facts::filed) {
                Some((collector, _)) => {
                    format!("'{collector}' ({})", file.as_deref().unwrap_or_default())
                }
                None => "a collector".to_string(),
            };
            format!(
                "{kind} '{id}' is a fact collected by {by}: it changes when its source does and `specforge collect` \
                 runs, never by an edit"
            )
        }
    };
    Err(fact(number, plan, what))
}

/// A delete of `id` that unlinks the references to it would drop the names the facts that name it hold: refused for
/// every caller, since a fact is no edit's to change, and a source attribute is no text to delete without guessing
/// (ADR 0346 D7).
fn collected_referrers(
    view: &ProjectView<'_>,
    number: usize,
    plan: bool,
    id: &str,
) -> Result<(), OpError> {
    let scopes = view.graph().scopes();
    let Found::One(path) = scopes.find(id) else {
        return Ok(());
    };
    let kinds = view.registries().kinds();
    let named = view
        .graph()
        .edges_to(path.as_str())
        .into_iter()
        .find(|edge| {
            scopes
                .kind(edge.source.as_str())
                .is_some_and(|kind| kinds.is_collected(kind.as_str()))
        });
    match named {
        Some(edge) => Err(fact(
            number,
            plan,
            format!(
                "{id} is named by '{}' of the fact '{}', which an edit cannot rewrite; change the source it is read \
                 from, run `specforge collect`, then delete it",
                edge.label, edge.source
            ),
        )),
        None => Ok(()),
    }
}

/// A rename of `id` refused for every caller, the editor's own included: a collected entity (ADR 0327). The facts
/// that name it are the rename plan's to rewrite (ADR 0346 D7). `rename::plan` asks it first, so the LSP's direct call
/// is refused too.
pub(crate) fn collected_rename(view: &ProjectView<'_>, id: &str) -> Result<(), OpError> {
    let kinds = Kinds {
        view,
        made: BTreeMap::new(),
        renamed: BTreeMap::new(),
    };
    match kinds.of(id) {
        Some(kind) => collected(view, 1, false, &kind, Some(id)),
        None => Ok(()),
    }
}

fn fact(number: usize, plan: bool, what: String) -> OpError {
    let at = if plan {
        format!("operation {number}: ")
    } else {
        String::new()
    };
    refuse(
        OpErrorKind::PermissionDenied,
        COLLECTED,
        number,
        plan,
        format!("{at}{what}"),
    )
    .with_suggestion("change what the collector reads, then run `specforge collect`")
}

fn refuse(
    kind: OpErrorKind,
    code: &'static str,
    number: usize,
    plan: bool,
    message: String,
) -> OpError {
    let error = OpError::new(kind, code, message);
    if plan {
        error.with_data(&serde_json::json!({"op": number}))
    } else {
        error
    }
}

/// Whether `origin` may set a harness value of a field `declaring` declares: a command, collector or hook of that
/// extension, or of one whose handshake names it a peer dependency.
pub(crate) fn may_write_harness(view: &ProjectView<'_>, origin: &Origin, declaring: &str) -> bool {
    let (Origin::Command { extension, .. }
    | Origin::Collector { extension }
    | Origin::Hook { extension }) = origin
    else {
        return false;
    };
    extension == declaring
        || view
            .registries()
            .declarations()
            .iter()
            .find(|d| d.name() == extension)
            .is_some_and(|d| {
                d.handshake
                    .peer_dependencies
                    .iter()
                    .any(|peer| peer.name == declaring)
            })
}
