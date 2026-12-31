//! `specforge trace` and `specforge.trace`: traceability chains, one
//! operation over the project view (ADR 0015): an entity of a kind an
//! extension declares a route from is traced along it (ADR 0330), any other by
//! its reach both ways; and the vocabulary of what falls short ([`Gap`]: a
//! missing link, or a plan gap).

use serde::Serialize;
use specforge_common::Sym;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_graph::{Direction, FieldForms, Graph, Node};
use specforge_registry::{CandidateVocabulary, RegistryBuild};
use std::collections::{BTreeMap, BTreeSet};

mod ask;
mod route;

pub use ask::{
    Ask, ENTITY_WITH_IN, ENTITY_WITH_PLAN, PLAN_WITH_IN, PLAN_WITH_ROUTE, ROUTE_OF_ANOTHER_KIND,
    TraceField, TraceRequest, UNKNOWN_ROUTE,
};
pub use route::{Annotated, Partial, RouteMatch, RouteTrace, StepTrace, route_traces};

use specforge_common::{Diagnostic, codes};
use specforge_project::select::Selection;
use specforge_registry::Route;

use crate::read::plan::PlanGap;
use crate::view::{EntityField, ProjectView};
use crate::{Noticed, OpError, OpErrorKind, Refusal};

#[derive(Debug, Serialize, Shape)]
pub struct TraceChain {
    pub entity_id: Data<String>,
    pub entity_kind: Data<String>,
    pub upstream: Vec<TraceLink>,
    pub downstream: Vec<TraceLink>,
    /// Expected links the traced entity lacks. Only the traced
    /// entity's: each entity's own trace reports its gaps, so a trace of
    /// every entity lists each gap once, and a trace of one entity is not
    /// buried under the gaps of everything below it.
    pub missing: Vec<MissingLink>,
}

impl TraceChain {
    /// The traced entity and every entity its chain links.
    fn reached(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.entity_id.as_str()).chain(
            self.upstream
                .iter()
                .chain(&self.downstream)
                .map(|link| link.entity_id.as_str()),
        )
    }
}

/// Whether a link of a chain exists in the graph (`TraceLinkStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Shape)]
#[serde(rename_all = "lowercase")]
pub enum TraceLinkStatus {
    Resolved,
    Missing,
}

#[derive(Debug, Serialize, Shape)]
#[shape(define)]
pub struct TraceLink {
    pub entity_id: Data<String>,
    pub entity_kind: Data<String>,
    pub edge_label: Data<String>,
    pub depth: usize,
    pub status: TraceLinkStatus,
}

/// An expected link an entity of the chain lacks: a reference field the registries lead its
/// kind to have, which it writes no reference in and no edge of carries (ADR 0232). Always has
/// status `missing`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Shape)]
#[shape(define)]
pub struct MissingLink {
    /// The entity that lacks the edge.
    pub from: Data<String>,
    pub from_kind: Data<String>,
    /// The field that would declare the edge — the graph's edge label.
    pub edge_label: Data<String>,
    /// The registered edge type the field instantiates, if it names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_type: Option<Data<String>>,
    /// The kind the edge would point at.
    pub expected_kind: Data<String>,
    /// Always 1: the link would leave the traced entity (depth 0).
    pub depth: usize,
    /// The field is required, not just declared.
    pub required: bool,
    pub status: TraceLinkStatus,
}

/// An outgoing edge one kind is expected to have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedEdge {
    /// The field that declares the edge, used as the graph's edge label.
    pub label: String,
    pub edge_type: Option<String>,
    pub target_kind: String,
    pub required: bool,
}

/// The edges each kind is expected to have, derived from the registries
/// only — the core knows nothing about any kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceExpectations {
    by_kind: BTreeMap<String, Vec<ExpectedEdge>>,
}

impl TraceExpectations {
    /// No expectations: traces flag nothing as missing.
    pub fn new() -> Self {
        Self::default()
    }

    /// A required reference field is always an expected edge. Otherwise a
    /// reference field is expected when:
    /// - the kind it points at is loaded: a field whose target no loaded
    ///   extension declares is an optional peer;
    /// - the extension that declares the kind declares the field: fields
    ///   another extension adds to the kind (entity enhancements) are
    ///   opt-in;
    /// - it points at another kind: a self-relation (`depends_on`,
    ///   `extends`, `superseded_by`...) is a hierarchy or ordering whose
    ///   roots or leaves lack it by construction.
    pub fn of(build: &RegistryBuild) -> Self {
        let (fields, kinds) = (build.fields(), build.kinds());
        let mut expectations = Self::new();
        for (kind, field, entry) in fields.iter() {
            let Some(target) = entry.declared().target_kind.as_deref() else {
                continue;
            };
            let is_reference = entry.field_type().is_reference();
            let own_field = kinds
                .get(kind)
                .is_some_and(|k| k.source_extension == entry.source_extension());
            if !is_reference
                || !kinds.contains(target)
                || !(own_field || entry.declared().required)
                || (target == kind && !entry.declared().required)
            {
                continue;
            }
            expectations.expect(
                kind,
                ExpectedEdge {
                    label: field.to_string(),
                    edge_type: build
                        .edges()
                        .written_by(kind, field)
                        .map(|edge| edge.label().to_string()),
                    target_kind: target.to_string(),
                    required: entry.declared().required,
                },
            );
        }
        expectations
    }

    /// Expect entities of `kind` to have `edge`.
    pub fn expect(&mut self, kind: &str, edge: ExpectedEdge) {
        let edges = self.by_kind.entry(kind.to_string()).or_default();
        edges.push(edge);
        edges.sort_by(|a, b| a.label.cmp(&b.label));
        edges.dedup_by(|a, b| a.label == b.label);
    }

    /// The edges `kind` is expected to have, ordered by label.
    pub fn for_kind(&self, kind: &str) -> &[ExpectedEdge] {
        self.by_kind.get(kind).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn is_empty(&self) -> bool {
        self.by_kind.is_empty()
    }
}

/// What a trace request asks to trace (`Ask::Trace`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'t> {
    /// One entity's trace.
    Entity(&'t str),
    /// The traces of every entity within one, ordered by entity id: it, every entity its scope holds at any depth,
    /// and every entity one reference away from one of those, either way (ADR 0355).
    Within(&'t str),
    /// Every entity's trace, ordered by entity id.
    Every,
}

/// What a trace follows from an entity (ADR 0330).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follow<'a> {
    /// The route its kind's extensions declare, else its reach both ways.
    Declared,
    /// The route of this qualified name (`<extension>/<route>`, `shop/order-thread`).
    Route(&'a str),
    /// Its reach both ways, whatever routes start at its kind: the generic [`chain`].
    Reach,
}

/// One entity's trace: its reach both ways, or a route's thread.
#[derive(Debug, Serialize, Shape)]
#[serde(untagged)]
pub enum Trace {
    Chain(TraceChain),
    Route(Box<RouteTrace>),
}

/// Some entities' traces, ordered by entity id: the document `specforge
/// trace --format json` writes with no entity or within one,
/// `{schema_version, traces}`, and `specforge.trace` answers for `in`.
#[derive(Debug, Serialize, Shape)]
pub struct Traces {
    pub schema_version: String,
    pub traces: Vec<Trace>,
}

/// What a trace computed, as the document it serializes as: one entity's
/// trace, `{schema_version, ...}` and the trace's fields, or every entity's,
/// `{schema_version, traces}`.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum TraceOutcome {
    One(TraceDocument<Trace>),
    Every(Traces),
}

impl TraceOutcome {
    /// Its traces: the traced entity's, or every entity's in id order.
    pub fn traces(&self) -> &[Trace] {
        match self {
            TraceOutcome::One(document) => std::slice::from_ref(&document.trace),
            TraceOutcome::Every(every) => &every.traces,
        }
    }
}

/// One entity's trace as the document `specforge trace <entity> --format
/// json` writes: `{schema_version, entity_id, entity_kind, ...}`.
#[derive(Debug, Serialize, Shape)]
pub struct TraceDocument<T> {
    pub schema_version: String,
    #[serde(flatten)]
    pub trace: T,
}

/// Trace `target` in the view's graph, following `follow`: one entity's
/// trace, or every entity's within one ([`Target::Within`]) or in the graph (with
/// [`Follow::Route`], each of those of the route's start kind). Its notices are what versioning the schema reported
/// (I016, W053; ADR 0111) and each step or annotation the followed routes
/// skip (I210). An entity the graph lacks is `view::not_found` (E003, with
/// its did-you-mean), about `in` for [`Target::Within`]; a route no loaded
/// extension declares, or one of another kind than a traced entity's, is
/// invalid input about the route.
pub fn trace(
    view: &ProjectView,
    target: Target,
    follow: Follow,
) -> Result<Noticed<TraceOutcome>, Refusal<TraceField>> {
    match target {
        Target::Entity(entity_id) => Ok(trace_one(view, entity_id, follow)?.map(TraceOutcome::One)),
        Target::Within(entity_id) => {
            Ok(trace_within(view, entity_id, follow)?.map(TraceOutcome::Every))
        }
        Target::Every => {
            let tracer = Tracer::new(view, follow)?;
            Ok(traces(view, tracer, view.graph().nodes()).map(TraceOutcome::Every))
        }
    }
}

/// Every entity within `entity_id` traced ([`within`]): the document of a trace of every entity, bounded by the
/// entity's scope and one reference away. An entity the graph lacks is not found about `in`.
pub fn trace_within(
    view: &ProjectView,
    entity_id: &str,
    follow: Follow,
) -> Result<Noticed<Traces>, Refusal<TraceField>> {
    let tracer = Tracer::new(view, follow)?;
    let node = view.entity(entity_id, TraceField::In)?.node;
    Ok(traces(view, tracer, within(view.graph(), node)))
}

/// `nodes` traced in id order, those of a named route's start kind only.
fn traces<'a>(view: &ProjectView, mut tracer: Tracer<'a>, nodes: Vec<&Node>) -> Noticed<Traces> {
    let mut nodes: Vec<&Node> = nodes
        .into_iter()
        .filter(|node| {
            tracer
                .named
                .is_none_or(|route| route.start == node.kind.raw.as_str())
        })
        .collect();
    nodes.sort_by(|a, b| a.id.raw.as_str().cmp(b.id.raw.as_str()));
    let traces = nodes.into_iter().map(|node| tracer.trace(node)).collect();
    tracer.noticed(Traces {
        schema_version: view.versioned_schema().version().to_string(),
        traces,
    })
}

/// The entities a trace within `node` follows: `node`, every entity its scope holds at any depth, and every entity
/// one edge away from one of those, either way, each once. A named route keeps those of its start kind ([`trace`]);
/// the one hop reaches an unscoped entity a member references (a requirement a phase names) without leaving the
/// scope's neighbourhood.
fn within<'g>(graph: &'g Graph, node: &'g Node) -> Vec<&'g Node> {
    let id = node.id.raw;
    let mut members = graph.scopes().within(id.as_str());
    members.push(id);
    let mut traced: BTreeSet<Sym> = members.iter().copied().collect();
    for member in &members {
        traced.extend(
            graph
                .edges_from(member.as_str())
                .into_iter()
                .map(|e| e.target),
        );
        traced.extend(
            graph
                .edges_to(member.as_str())
                .into_iter()
                .map(|e| e.source),
        );
    }
    traced
        .into_iter()
        .filter_map(|id| graph.node(id.as_str()))
        .collect()
}

/// [`trace`] of [`Target::Entity`]: one entity's trace, as its document.
pub fn trace_one(
    view: &ProjectView,
    entity_id: &str,
    follow: Follow,
) -> Result<Noticed<TraceDocument<Trace>>, Refusal<TraceField>> {
    let mut tracer = Tracer::new(view, follow)?;
    let node = view.entity(entity_id, TraceField::EntityId)?.node;
    if let Some(route) = tracer.named
        && route.start != node.kind.raw.as_str()
    {
        return Err(another_kind(route, entity_id, node.kind.raw.as_str()));
    }
    let trace = tracer.trace(node);
    Ok(tracer.noticed(TraceDocument {
        schema_version: view.versioned_schema().version().to_string(),
        trace,
    }))
}

/// One trace request: what it follows, and the routes it followed, whose skips its notices say.
struct Tracer<'a> {
    view: &'a ProjectView<'a>,
    follow: Follow<'a>,
    /// The route [`Follow::Route`] names.
    named: Option<&'a Route>,
    expectations: TraceExpectations,
    selection: Selection<'a>,
    followed: Vec<&'a Route>,
}

impl<'a> Tracer<'a> {
    /// The request following `follow`; a route no loaded extension declares is refused.
    fn new(view: &'a ProjectView<'a>, follow: Follow<'a>) -> Result<Self, Refusal<TraceField>> {
        let named = match follow {
            Follow::Route(name) => Some(named_route(view, name)?),
            Follow::Declared | Follow::Reach => None,
        };
        Ok(Tracer {
            view,
            follow,
            named,
            expectations: TraceExpectations::of(view.registries()),
            selection: Selection::of(view.graph(), view.registries()),
            followed: Vec::new(),
        })
    }

    /// `node`'s trace: along the route it follows, else its reach.
    fn trace(&mut self, node: &Node) -> Trace {
        let route = match self.follow {
            Follow::Declared => self
                .view
                .registries()
                .routes()
                .followed(node.kind.raw.as_str()),
            Follow::Route(_) => self.named,
            Follow::Reach => None,
        };
        match route {
            Some(route) => {
                if !self.followed.iter().any(|seen| seen.name == route.name) {
                    self.followed.push(route);
                }
                Trace::Route(Box::new(RouteTrace::of(
                    self.view,
                    &self.selection,
                    route,
                    node,
                )))
            }
            None => Trace::Chain(traced(
                self.view.graph(),
                self.view.registries().field_forms(),
                node,
                &self.expectations,
            )),
        }
    }

    /// `value`, with what versioning the schema reported and each followed route's skips.
    fn noticed<T>(self, value: T) -> Noticed<T> {
        let mut notices = self.view.versioned_schema().notices();
        let registries = self.view.registries();
        let registered = |kind: &str| registries.kinds().contains(kind);
        notices.extend(
            self.followed
                .into_iter()
                .flat_map(|route| skipped(registries.candidates(), registered, route)),
        );
        Noticed::new(value, notices)
    }
}

/// The route of the qualified `name`: refused, listing the routes, when no loaded extension declares it.
fn named_route<'v>(view: &ProjectView<'v>, name: &str) -> Result<&'v Route, Refusal<TraceField>> {
    let routes = view.registries().routes();
    routes.named(name).ok_or_else(|| {
        let known: Vec<&str> = routes.iter().map(|route| route.name.as_str()).collect();
        let available = if known.is_empty() {
            "no loaded extension declares a route".to_string()
        } else {
            format!("available: {}", known.join(", "))
        };
        OpError::new(
            OpErrorKind::InvalidInput,
            UNKNOWN_ROUTE,
            format!("Unknown route '{name}' ({available})"),
        )
        .about(TraceField::Route)
    })
}

/// The refusal of a route that starts at another kind than the traced entity's.
fn another_kind(route: &Route, entity_id: &str, kind: &str) -> Refusal<TraceField> {
    OpError::new(
        OpErrorKind::InvalidInput,
        ROUTE_OF_ANOTHER_KIND,
        format!(
            "route '{}' starts at kind '{}', and '{entity_id}' is a '{kind}'",
            route.name, route.start
        ),
    )
    .about(TraceField::Route)
}

/// I210 for each step or annotation `route` skips (it reaches a kind of an optional peer the project does not load),
/// with the remedy `candidates` gives for its kind: the declarers that declare no kind `registered` holds, else all
/// of them, saying so (ADR 0373 D4).
fn skipped(
    candidates: &CandidateVocabulary,
    registered: impl Fn(&str) -> bool + Copy,
    route: &Route,
) -> Vec<Diagnostic> {
    route
        .skipped
        .iter()
        .map(|skip| {
            Diagnostic::new(
                codes::I210,
                format!(
                    "route '{}' skips {skip}: kind '{}' is not loaded",
                    route.name, skip.kind
                ),
            )
            .with_suggestion(candidates.kind_remedy(&skip.kind, registered))
        })
        .collect()
}

/// The chain of `entity_id` both ways, with every edge the registries lead
/// it to have, and it lacks, flagged as missing: the reach, whatever routes
/// start at its kind. Its notices are what versioning the schema reported
/// (I016, W053; ADR 0111). An entity the graph lacks is `view::not_found`
/// (E003, with its did-you-mean).
pub fn chain(
    view: &ProjectView,
    entity_id: &str,
) -> Result<Noticed<TraceDocument<TraceChain>>, Refusal<EntityField>> {
    let expectations = TraceExpectations::of(view.registries());
    let graph = view.graph();
    let forms = view.registries().field_forms();
    let versioned = view.versioned_schema();
    let node = view.entity(entity_id, EntityField::EntityId)?.node;
    let chain = traced(graph, forms, node, &expectations);
    Ok(Noticed::new(
        TraceDocument {
            schema_version: versioned.version().to_string(),
            trace: chain,
        },
        versioned.notices(),
    ))
}

/// What the trace chains of some entities reach, and which of it owes
/// proof: the trace prompt's read view (ADR 0015 D4, P1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affected {
    /// The seeds and every entity their chains reach, sorted by ID.
    pub entities: Vec<String>,
    /// The affected entities whose standing counts toward coverage
    /// ([`Standing::counts`](specforge_registry::Standing::counts)): they
    /// owe proof, whatever their tests say (the host judges none, ADR 0394
    /// D5). Sorted by ID.
    pub owing: Vec<String>,
}

/// The entities affected by `seeds` over `view`: each seed's chain as
/// `trace(view, Target::Entity(seed), Follow::Reach)` computes it. A seed the graph lacks
/// is `view::not_found` (E003, with its
/// did-you-mean). It reads no test report.
pub fn affected<'s>(
    view: &ProjectView,
    seeds: impl IntoIterator<Item = &'s str>,
) -> Result<Affected, OpError> {
    let expectations = TraceExpectations::of(view.registries());
    let graph = view.graph();
    let forms = view.registries().field_forms();
    let mut entities = BTreeSet::new();
    for seed in seeds {
        let node = view
            .entity(seed, EntityField::EntityId)
            .map_err(|refusal| refusal.error)?
            .node;
        let chain = traced(graph, forms, node, &expectations);
        entities.extend(chain.reached().map(str::to_string));
    }
    let standings = view.entities();
    let owing = entities
        .iter()
        .filter(|id| standings.standing(id).is_some_and(|s| s.counts()))
        .cloned()
        .collect();
    Ok(Affected {
        entities: entities.into_iter().collect(),
        owing,
    })
}

/// The chain of `entity_id` both ways, with every expected link it lacks
/// flagged as missing.
fn traced(
    graph: &Graph,
    forms: &FieldForms,
    root: &Node,
    expectations: &TraceExpectations,
) -> TraceChain {
    let entity_id = root.id.raw.as_str();
    TraceChain {
        entity_id: Data(entity_id.to_string()),
        entity_kind: Data(root.kind.raw.to_string()),
        upstream: links(graph, entity_id, Direction::Incoming),
        downstream: links(graph, entity_id, Direction::Outgoing),
        missing: missing_links(graph, forms, root, expectations),
    }
}

/// What falls short, in one vocabulary (CONTEXT.md), as the `McpTraceGap` row
/// the trace prompt lists: a missing link, an expected edge a traced entity
/// lacks (`source_entity` the entity, `target_entity` the kind it would point
/// at, `missing_link_type` "missing_link"); or a plan gap, how an agent plan
/// falls short of the graph (its own fields). A written reference to an entity that does not
/// exist is neither: it is E003, `check`'s business (ADR 0232).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct Gap {
    source_entity: Data<String>,
    target_entity: Data<String>,
    missing_link_type: Data<String>,
    gap_context: String,
}

impl From<&MissingLink> for Gap {
    fn from(link: &MissingLink) -> Self {
        let required = if link.required { " (required)" } else { "" };
        Gap {
            source_entity: link.from.clone(),
            target_entity: link.expected_kind.clone(),
            missing_link_type: "missing_link".into(),
            gap_context: format!(
                "{} '{}' has no '{}' link to {} {}{required}",
                link.from_kind,
                link.from,
                link.edge_label,
                article(&link.expected_kind),
                link.expected_kind
            ),
        }
    }
}

/// "an" before a kind name that starts with a vowel, else "a".
fn article(kind: &str) -> &'static str {
    if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

impl From<&PlanGap> for Gap {
    fn from(gap: &PlanGap) -> Self {
        Gap {
            source_entity: gap.source.clone(),
            target_entity: gap.target.clone(),
            missing_link_type: Data(gap.kind.as_str().to_string()),
            gap_context: gap.context.clone(),
        }
    }
}

/// The expected links `node` lacks, one hop from it: each expected field
/// it does not give its link ([`Graph::linked_fields`], ADR 0232). A
/// reference that does not resolve is written, so it is E003, `check`'s,
/// never a missing link.
fn missing_links(
    graph: &Graph,
    forms: &FieldForms,
    node: &Node,
    expectations: &TraceExpectations,
) -> Vec<MissingLink> {
    let (entity_id, kind) = (node.id.raw.as_str(), node.kind.raw.as_str());
    let linked = graph.linked_fields(forms, node);
    expectations
        .for_kind(kind)
        .iter()
        .filter(|expected| !linked.contains(&Sym::new(&expected.label)))
        .map(|expected| MissingLink {
            from: Data(entity_id.to_string()),
            from_kind: Data(kind.to_string()),
            edge_label: Data(expected.label.clone()),
            edge_type: expected.edge_type.clone().map(Data),
            expected_kind: Data(expected.target_kind.clone()),
            depth: 1,
            required: expected.required,
            status: TraceLinkStatus::Missing,
        })
        .collect()
}

/// `entity_id`'s links one way: what the graph's directed reach reaches, by depth, then id.
fn links(graph: &Graph, entity_id: &str, direction: Direction) -> Vec<TraceLink> {
    let mut links: Vec<TraceLink> = graph
        .reach_directed(entity_id, direction)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|reached| {
            let (_, label) = reached.via?; // the root has none
            let node = graph.node(reached.id.as_str())?;
            Some(TraceLink {
                entity_id: Data(reached.id.to_string()),
                entity_kind: Data(node.kind.raw.to_string()),
                edge_label: Data(label.to_string()),
                depth: reached.depth,
                status: TraceLinkStatus::Resolved,
            })
        })
        .collect();
    links.sort_by(|a, b| a.depth.cmp(&b.depth).then(a.entity_id.cmp(&b.entity_id)));
    links
}

#[cfg(test)]
mod tests {
    use super::{CandidateVocabulary, Route, article, skipped};
    use specforge_registry::Skipped;

    #[test]
    fn the_missing_link_sentence_writes_an_before_a_vowel() {
        assert_eq!(article("event"), "an");
        assert_eq!(article("invariant"), "an");
        assert_eq!(article("port"), "a");
    }

    #[test]
    fn i210_names_every_extension_that_declares_the_skipped_kind() {
        let route = Route {
            name: "acme/proof-thread".to_string(),
            extension: "@acme/routes".to_string(),
            description: None,
            start: "claim".to_string(),
            default: true,
            annotations: Vec::new(),
            steps: Vec::new(),
            skipped: vec![Skipped {
                step: "check".to_string(),
                annotation: None,
                kind: "check".to_string(),
            }],
        };
        // `@aaa/other` also declares `claim`, which is registered when `claim_loaded`.
        let offered = |owners: &str, claim_loaded: bool| {
            let text = format!(r#"{{"kinds": {{"check": [{owners}], "claim": ["@aaa/other"]}}}}"#);
            let registered = |kind: &str| claim_loaded && kind == "claim";
            let notices = skipped(&CandidateVocabulary::from_json(&text), registered, &route);
            assert_eq!(notices.len(), 1, "{notices:?}");
            assert_eq!(notices[0].code, "I210");
            assert_eq!(
                notices[0].message,
                "route 'acme/proof-thread' skips step 'check': kind 'check' is not loaded"
            );
            notices[0].suggestion.clone().unwrap()
        };
        let suggested = |owners: &str| offered(owners, false);
        // `@aaa/other` is the first declarer: an answer that takes it alone hides `@acme/proof`.
        assert_eq!(
            suggested(r#""@aaa/other", "@acme/proof""#),
            "install one of the extensions that declare it with: `specforge add @aaa/other` or `specforge add @acme/proof`"
        );
        assert_eq!(
            suggested(r#""@acme/proof""#),
            "install it with: specforge add @acme/proof"
        );
        // Adding `@aaa/other` would declare the loaded `claim` again (E026): `@acme/proof` alone.
        assert_eq!(
            offered(r#""@aaa/other", "@acme/proof""#, true),
            "install it with: specforge add @acme/proof"
        );
        // A keyword written with no extension is not named: the empty vocabulary.
        assert_eq!(
            suggested(""),
            "search for an extension that provides it with: specforge extensions search check"
        );
    }
}
