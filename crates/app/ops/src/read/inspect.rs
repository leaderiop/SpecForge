//! Inspect: what one entity is, as a read view over the project view
//! (ADR 0015, section "Inspect"). MCP `specforge.inspect` renders it as
//! JSON, the LSP hover as markdown, the context prompt as its payload;
//! none of them reads the graph or the registries for it, and those that
//! show coverage ask [`coverage`] for it.

use specforge_common::remedy::Data;
use std::collections::BTreeMap;

use specforge_common::Diagnostic;
use specforge_common::coverage::Status;
use specforge_emitter::context::Headline;
use specforge_graph::{Members, Node, Obligation};
use specforge_project::values::ValueRow;
use specforge_protocol_types::Judgement;
use specforge_registry::{KindRegistryEntry, Standing};

use crate::Refusal;
use crate::read::navigate::{References, is_about};
use crate::view::{Entity, EntityField, ProjectView};

/// How the hover and the review document quote a statement (ADR 0152 D6) and list obligations
/// (ADR 0273).
pub use specforge_emitter::json::{JudgementJson, ValueCheckJson};
pub use specforge_emitter::markdown::{obligations_table, quote};

/// Everything a surface shows about one entity, borrowed from the view.
#[derive(Debug, Clone)]
pub struct EntityFacts<'v> {
    /// The entity: id, kind, title, block span, and its fields in
    /// declaration order (a struct member named `verify` and the verify
    /// statements are two entries).
    pub node: &'v Node,
    /// What it holds, as every output writes it: its fields' values, their annotations and its
    /// methods (ADR 0222). The hover, MCP inspect and the context prompt read this, not the node.
    pub members: Members,
    /// Its kind's registry entry: the declaring extension, the kind's
    /// description, `supports_verify`, `singleton`. `None` for a kind no
    /// loaded extension declares.
    pub kind: Option<&'v KindRegistryEntry>,
    /// The statement its extension declares headline and normative (a
    /// behavior's `contract`): the field and its field text, whatever its
    /// written shape (ADR 0228); `None` when its kind declares none.
    pub headline: Option<Headline>,
    /// How the coverage rule counts it: its standing in the view's entity
    /// snapshot (ADR 0019), `testable`, `obligated()`, `exempt()`.
    /// Independent of the recorded report.
    pub standing: &'v Standing,
    /// Its `verify` statements, in declaration order: the records every output
    /// writes (ADR 0273), borrowed from the view's entity snapshot (ADR 0019).
    pub obligations: &'v [Obligation],
    /// The references to it and the ones it makes (ADR 0016 D2), in graph
    /// edge order.
    pub references: References,
    /// The diagnostics the view reports about it (`navigate::is_about`:
    /// what their data names, else the innermost block holding their
    /// span), in the order they are reported.
    pub diagnostics: Vec<Diagnostic>,
    /// Where each judged rule that judges it stands (ADR 0290), in the order of the rules' codes; a gated rule is
    /// absent.
    pub judgements: Vec<Judgement>,
    /// One row per checker per checked value it holds (ADR 0336), in collection order; empty when none.
    pub checks: Vec<ValueCheckJson>,
}

/// An entity's coverage: its coverage status (ADR 0216), and nothing of
/// proof (ADR 0394 D5). No verdict, test count or failing count is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityCoverage {
    /// Its coverage status: its standing's ([`Standing::status`]).
    pub status: Status,
}

/// The coverage of an entity `inspect` answered, read from its standing:
/// what MCP inspect reports (`coverage_status`) and the hover's Coverage
/// line. It reads no test report, so it cannot fail.
pub fn coverage(facts: &EntityFacts) -> EntityCoverage {
    EntityCoverage {
        status: facts.standing.status(),
    }
}

/// The facts of the entity `entity_id`, with the diagnostics the view
/// reports about it (MCP: its call target's; the LSP: what it published).
/// An entity the graph lacks is `view::not_found`.
pub fn inspect<'v>(
    view: &ProjectView<'v>,
    entity_id: &str,
) -> Result<EntityFacts<'v>, Refusal<EntityField>> {
    let graph = view.graph();
    let Entity {
        node,
        record,
        standing,
    } = view.entity(entity_id, EntityField::EntityId)?;
    Ok(EntityFacts {
        node,
        members: Members::of(node, view.registries().field_forms(), graph).with_computed(
            node.id.raw,
            view.computed(),
            graph,
        ),
        kind: view.registries().kinds().get(node.kind.raw.as_str()),
        headline: specforge_emitter::context::headline_statement(node, view.registries().fields()),
        standing,
        obligations: &record.obligations,
        references: References::of(view, entity_id),
        diagnostics: view
            .reported()
            .into_iter()
            .filter(|d| is_about(graph, d, entity_id))
            .collect(),
        judgements: view
            .project()
            .judgements()
            .of(node.id.raw.as_str())
            .cloned()
            .collect(),
        checks: view
            .project()
            .value_checks()
            .of(node.id.raw.as_str())
            .iter()
            .map(value_check)
            .collect(),
    })
}

/// One row as every output writes it.
fn value_check(row: &ValueRow) -> ValueCheckJson {
    ValueCheckJson {
        field: Data(row.field.clone()),
        item: row.item,
        value: row.value.clone(),
        checker: Data(row.checker.to_string()),
        status: row.status,
        outcome: row.outcome_class.as_ref().map(ToString::to_string),
        observed_at: row.observed_at,
        from_cache: row.from_cache,
        codes: row.codes.clone().into_iter().map(Data).collect(),
    }
}

/// Every entity's checked values, by id: what `--with-checks` adds to an export.
pub fn value_checks(view: &ProjectView) -> BTreeMap<String, Vec<ValueCheckJson>> {
    view.project()
        .value_checks()
        .iter()
        .map(|(id, rows)| (id.to_string(), rows.iter().map(value_check).collect()))
        .collect()
}
