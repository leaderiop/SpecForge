use serde::Serialize;
use specforge_common::Sym;
use specforge_common::coverage::Status;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_graph::Node;
use specforge_graph::field_form::FieldJson;
use specforge_graph::{AnnotationJson, Computed, Members, MethodJson, Obligation};
use specforge_registry::FieldRegistry;
use specforge_registry::snapshot::field_text;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Shape)]
pub(crate) struct ContextNode {
    id: Data<String>,
    kind: Data<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    /// The fields an extension declares `headline` (a contract, a status),
    /// by name.
    #[serde(flatten, serialize_with = "specforge_common::remedy::data_keys")]
    #[shape(as = BTreeMap<String, String>)]
    headline: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verify: Option<Vec<Obligation>>,
    /// Every field it holds that is not lifted, by name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(serialize_with = "specforge_common::remedy::data_keys")]
    #[shape(as = BTreeMap<String, FieldJson>)]
    fields: BTreeMap<String, FieldJson>,
    /// Each annotated field's annotations, by path (ADR 0222).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(serialize_with = "specforge_common::remedy::data_keys")]
    #[shape(as = BTreeMap<String, Vec<AnnotationJson>>)]
    annotations: BTreeMap<String, Vec<AnnotationJson>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    methods: Vec<MethodJson>,
    /// The entity's coverage status, when the export was given verdicts
    /// (`EmitOptions::coverage`): what `specforge query --include-coverage`
    /// shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    coverage_status: Option<Status>,
    /// The written paths of the fields and members in `fields` a compute pass gave (ADR 0287); omitted when none.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    computed: BTreeSet<Data<String>>,
    /// Each checked value's outcome (ADR 0336), when the export was asked for them; omitted when none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    checks: Vec<crate::json::ValueCheckJson>,
}

/// Keys a context node has of its own, which no headline field may take.
const NODE_KEYS: [&str; 10] = [
    "id",
    "kind",
    "title",
    "verify",
    "fields",
    "annotations",
    "methods",
    "coverage_status",
    "computed",
    "checks",
];

/// The fields of `node` its extension declares `headline`, as their field text
/// (ADR 0019, ADR 0228), for the context node's top level.
pub(crate) fn headline_fields(node: &Node, registry: &FieldRegistry) -> BTreeMap<String, String> {
    node.fields
        .entries()
        .iter()
        .filter(|entry| is_headline(node, entry.key.as_str(), registry))
        .filter(|entry| !NODE_KEYS.contains(&entry.key.as_str()))
        .map(|entry| (entry.key.to_string(), field_text(&entry.value)))
        .collect()
}

/// The statement that states what `node` promises, as an agent reads it first:
/// which field states it, and its field text (ADR 0019, ADR 0228), whatever
/// its written shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Headline {
    pub field: Sym,
    pub text: String,
}

impl std::fmt::Display for Headline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// The first field of `node` its extension declares both `headline` and
/// `normative` (a behavior's or an event's `contract`; a `status` is headline
/// but not normative), with its field text. `None` when its kind declares none.
pub fn headline_statement(node: &Node, registry: &FieldRegistry) -> Option<Headline> {
    node.fields.entries().iter().find_map(|entry| {
        registry
            .get(node.kind.raw.as_str(), entry.key.as_str())
            .is_some_and(|f| f.declared().headline && f.declared().normative)
            .then(|| Headline {
                field: entry.key,
                text: field_text(&entry.value),
            })
    })
}

fn is_headline(node: &Node, field: &str, registry: &FieldRegistry) -> bool {
    registry
        .get(node.kind.raw.as_str(), field)
        .is_some_and(|f| f.declared().headline)
}

/// `n` as the context export writes an entity: its title and obligations, and
/// every member it holds (`Members`, ADR 0222), each headline field lifted to
/// the top level as its field text (ADR 0236).
pub(crate) fn context_node(
    n: &Node,
    registry: &FieldRegistry,
    coverage_status: Option<Status>,
    computed: Option<&Computed>,
    checks: Option<&BTreeMap<String, Vec<crate::json::ValueCheckJson>>>,
) -> ContextNode {
    let headline = headline_fields(n, registry);
    let Members {
        mut fields,
        annotations,
        methods,
        computed,
        verdicts: _,
    } = crate::emit::members_of(n, computed);
    // A lifted field is not written twice.
    fields.retain(|name, _| !headline.contains_key(name));
    ContextNode {
        id: Data(n.id.raw.to_string()),
        kind: Data(n.kind.raw.to_string()),
        title: n.title.clone(),
        annotations,
        methods,
        headline,
        verify: {
            let statements = &n.obligations;
            (!statements.is_empty()).then(|| statements.iter().map(Obligation::of).collect())
        },
        fields,
        coverage_status,
        computed: computed.into_iter().map(Data).collect(),
        checks: checks
            .and_then(|all| all.get(n.id.raw.as_str()))
            .cloned()
            .unwrap_or_default(),
    }
}
