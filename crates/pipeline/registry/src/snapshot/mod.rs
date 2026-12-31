//! The entity snapshot (ADR 0019, ADR 0115): every entity of one built graph as every
//! check after the build reads it, taken once per compile and per session
//! check. It owns the field-text rule, the edge types of its edges (each
//! typed once, by the field that wrote it) and the one obligation rule ([`Standing`]). The registry checks and the rules read
//! its records; the pass input and the custom validators' context are
//! adapters over it.

mod computed;
mod record;
mod standing;
mod text;
mod wire;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use specforge_graph::{GraphBuild, written_fields};

use crate::compilation::RegistryBuild;
use crate::entity::{EdgeRecord, EntityRecord, RuleInput};
use specforge_common::Sym;
use specforge_graph::Found;
use specforge_protocol_types::{CompleteWhen, DanglingReason};

pub use standing::Standing;
pub use text::{field_items, field_text};

/// Every entity of one built graph, read with the registry build it was
/// built in (ADR 0019, ADR 0123): taken once per compile and per session check.
#[derive(Debug, Clone, Default)]
pub struct EntitySnapshot {
    /// In id order (the graph's node order).
    records: Vec<EntityRecord>,
    /// Parallel to `records`.
    standings: Vec<Standing>,
    /// The ids each record references (unique, in written order, resolved or not), parallel to
    /// `records`: what the custom validators' context reads.
    references: Vec<Vec<String>>,
    index: HashMap<String, usize>,
    /// In graph order.
    edges: Vec<EdgeRecord>,
    /// In id order.
    declared_types: Vec<String>,
    /// Each loaded kind's `complete_when`, by kind, as the registry kept it (ADR 0329 D4): what an entity's owner
    /// state is read from.
    complete_when: HashMap<String, CompleteWhen>,
    /// The loaded kinds a collector writes (ADR 0327): a pass is sent their facts only when it declares them, and a
    /// rule that names no kind judges none of them (ADR 0353).
    collected: BTreeSet<String>,
}

impl EntitySnapshot {
    /// The snapshot of the graph `build` holds, read with `registries`, the
    /// Registry build it was built in (`RegistryBuild::graph_of`, ADR 0123).
    pub fn of(build: &GraphBuild, registries: &RegistryBuild) -> Self {
        debug_assert!(
            build.inputs() == registries.graph_inputs(),
            "an entity snapshot reads only a graph built in its Registry build (RegistryBuild::graph_of, ADR 0123)"
        );
        let graph = build.graph();
        let nodes = graph.nodes();
        let kind_of: HashMap<&str, &str> = nodes
            .iter()
            .map(|n| (n.id.raw.as_str(), n.kind.raw.as_str()))
            .collect();
        // What W159 reads: each value as its file wrote it, before the build stored it (ADR 0234 D3).
        let written = written_fields(
            build.files().map(|(_, file)| file),
            &build.inputs().field_forms,
        );
        let (records, references): (Vec<EntityRecord>, Vec<Vec<String>>) = nodes
            .iter()
            .map(|node| {
                record::record(
                    graph,
                    &kind_of,
                    node,
                    written.get(&node.source_span),
                    registries,
                )
            })
            .unzip();
        // The one answer to "is this kind collected" that the rules and the obligation rule read.
        let collected: BTreeSet<String> = registries
            .kinds()
            .iter()
            .filter(|(_, entry)| entry.is_collected())
            .map(|(kind, _)| kind.clone())
            .collect();
        let standings = records
            .iter()
            .map(|record| Standing::of(record, registries, collected.contains(&record.kind)))
            .collect();
        let index = records
            .iter()
            .enumerate()
            .map(|(i, record)| (record.id.clone(), i))
            .collect();
        let declared_types = records
            .iter()
            .filter(|record| {
                registries
                    .kinds()
                    .get(&record.kind)
                    .is_some_and(|kind| kind.declared.declares_types)
            })
            .map(|record| record.id.clone())
            .collect();
        let complete_when = registries
            .kinds()
            .iter()
            .filter_map(|(kind, entry)| Some((kind.clone(), entry.complete_when()?.clone())))
            .collect();
        let edges = graph
            .edges()
            .iter()
            .map(|e| EdgeRecord {
                source: e.source.as_str().to_string(),
                target: e.target.as_str().to_string(),
                label: e.label.as_str().to_string(),
                edge_type: record::edge_type_of(
                    &kind_of,
                    registries,
                    e.source.as_str(),
                    e.label.as_str(),
                ),
            })
            .collect();
        EntitySnapshot {
            records,
            standings,
            references,
            index,
            edges,
            declared_types,
            complete_when,
            collected,
        }
    }

    /// Each dangling reference a fact holds that names a path a rename moved (`moved`: old path → the path it is now)
    /// suggests the path it is now, written as it writes the old one (ADR 0346 D7): a store collected after the rename
    /// that still names the old id is told the new one. It names the old path as a fact's reference names one (the
    /// path, or its end after a `/`, `specforge_common::facts::names`), and one moved path only; the kernel's close
    /// match stays the suggestion of the rest, and of a mistyped reference, which names an entity.
    pub fn suggest_moved(&mut self, moved: &BTreeMap<String, String>) {
        if moved.is_empty() {
            return;
        }
        let dangling = self.records.iter_mut().flat_map(|r| r.dangling.iter_mut());
        for reference in dangling.filter(|d| d.reason != DanglingReason::Mistyped) {
            let mut named = moved
                .iter()
                .filter(|(old, _)| specforge_common::facts::names(old, &reference.id));
            if let (Some((_, now)), None) = (named.next(), named.next()) {
                reference.did_you_mean =
                    Some(specforge_common::facts::respelled(now, &reference.id));
            }
        }
    }

    /// Every record, in id order: what the registry checks read.
    pub fn records(&self) -> &[EntityRecord] {
        &self.records
    }

    /// What the rules run over.
    pub fn rule_input(&self) -> RuleInput<'_> {
        RuleInput {
            entities: &self.records,
            edges: &self.edges,
            collected: &self.collected,
        }
    }

    /// Whether a collector writes the loaded kind `kind` (ADR 0327): its entities are facts.
    pub fn is_collected(&self, kind: &str) -> bool {
        self.collected.contains(kind)
    }

    /// Every entity with its standing, in id order.
    pub fn iter(&self) -> impl Iterator<Item = (&EntityRecord, &Standing)> {
        self.records.iter().zip(&self.standings)
    }

    /// The entity `id`, with its standing.
    pub fn get(&self, id: &str) -> Option<(&EntityRecord, &Standing)> {
        let i = *self.index.get(id)?;
        Some((&self.records[i], &self.standings[i]))
    }

    /// The entity `key` names: its path, a rooted path, or a unique suffix of one (ADR 0284) — the way a surface that
    /// holds no entity names one, as a test report does.
    pub fn find(&self, key: &str) -> Found {
        let exact = key.strip_prefix('/').unwrap_or(key);
        if self.index.contains_key(exact) {
            return Found::One(Sym::new(exact));
        }
        if key.starts_with('/') || key.contains(':') {
            return Found::None(Vec::new());
        }
        let tail = format!("/{key}");
        let mut matches: Vec<Sym> = self
            .records
            .iter()
            .filter(|r| r.id.ends_with(&tail))
            .map(|r| Sym::new(&r.id))
            .collect();
        matches.sort();
        match matches.as_slice() {
            [] => Found::None(Vec::new()),
            [one] => Found::One(*one),
            _ => Found::Ambiguous(matches),
        }
    }

    /// The standing of the entity `id`.
    pub fn standing(&self, id: &str) -> Option<&Standing> {
        self.get(id).map(|(_, standing)| standing)
    }

    /// Every entity's coverage status ([`Standing::status`]), by id.
    pub fn statuses(&self) -> BTreeMap<String, specforge_common::coverage::Status> {
        self.iter()
            .map(|(record, standing)| (record.id.clone(), standing.status()))
            .collect()
    }

    /// The kind of the entity `id`.
    pub fn kind_of(&self, id: &str) -> Option<&str> {
        self.get(id).map(|(record, _)| record.kind.as_str())
    }

    /// The graph's edges, in graph order.
    pub fn edges(&self) -> &[EdgeRecord] {
        &self.edges
    }

    /// The ids of the entities whose kind declares types (`declares_types`),
    /// in id order.
    pub fn declared_types(&self) -> &[String] {
        &self.declared_types
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

#[cfg(test)]
mod tests;
