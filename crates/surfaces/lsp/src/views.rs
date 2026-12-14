//! The requests only SpecForge's editor client asks (ADR 0268): the session's graph for its tree and
//! its graph view, and the entity under its cursor. Both answer from the session the other requests
//! read, buffers included.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use specforge_ops::read::export::{self, Format, Schema};
use specforge_ops::read::query::{self, QueryRequest};
use tower_lsp::jsonrpc::{Error, Result};
use tower_lsp::lsp_types::{Position, Url};

use crate::LspState;
use crate::answers::entity_under_cursor;
use crate::navigation::{Compiled, symbol_kind_from_entity};

/// The session's graph with each of its kinds' symbol kind (ADR 0268 D1).
pub const GRAPH: &str = "specforge/graph";
/// The entity the cursor names, as the graph writes it (ADR 0268 D1).
pub const ENTITY: &str = "specforge/entity";
/// Sent after each rebuild to a client that declared [`GRAPH_CHANGED_CAPABILITY`] (ADR 0268 D2).
pub const GRAPH_CHANGED: &str = "specforge/graphChanged";
/// The experimental client capability that asks for [`GRAPH_CHANGED`].
pub const GRAPH_CHANGED_CAPABILITY: &str = "specforgeGraphChanged";

/// A view the server could not build, its message text the editor shows a person: the display door (D-26).
fn failed(message: impl std::fmt::Display) -> Error {
    let mut error = Error::internal_error();
    error.message = crate::display::held_lines(&message.to_string()).into();
    error
}

/// `{ "graph": <Graph Protocol 1.0 document>, "kinds": { <kind>: <SymbolKind> }, "degrees": { <id>: <n> } }`:
/// the export `specforge export --format=graph --no-schema` writes, over the session (its open buffers
/// included, the last complete compile while one is out for an update), the symbol kind of every kind
/// its nodes hold ([`symbol_kind_from_entity`]), and each node's edges to and from *other* entities
/// (`Graph::degree(id).total()`: a self-edge counts for nothing, ADR 0174 D2). Nodes are the compile's:
/// a file typed since keeps its compiled lines. Each node and edge carries its `display` members beside its data
/// ([`node_display`], [`edge_display`]): the client shows only those and acts only on the data (D-27(4)).
pub fn graph(state: &LspState) -> Result<Value> {
    let exported = export::export(
        &state.view(),
        &export::Request {
            format: Some(Format::Graph),
            schema: Schema::Without,
            ..Default::default()
        },
    )
    .map_err(|refusal| failed(refusal.error.message))?;
    let mut graph: Value =
        serde_json::from_str(&exported.into_value_and_notices().0).map_err(failed)?;
    if let Some(nodes) = graph["nodes"].as_array_mut() {
        nodes.iter_mut().for_each(node_display);
    }
    if let Some(edges) = graph["edges"].as_array_mut() {
        edges.iter_mut().for_each(edge_display);
    }

    let kind_registry = state.kind_registry();
    let mut kinds = BTreeMap::new();
    let mut degrees = BTreeMap::new();
    for node in state.graph().nodes() {
        let kind = node.kind.raw.as_str();
        kinds
            .entry(kind.to_string())
            .or_insert_with(|| symbol_kind_from_entity(kind, kind_registry));
        degrees.insert(
            node.id.raw.to_string(),
            state.graph().degree(node.id.raw.as_str()).total(),
        );
    }
    Ok(json!({ "graph": graph, "kinds": kinds, "degrees": degrees }))
}

/// The Graph Protocol node of the entity the cursor at `position` of `uri` names
/// ([`entity_under_cursor`], ADR 0023 D5): what `specforge query <id> --depth 0` answers as its one
/// node. `None` where the cursor names no entity: a word in a string or a comment, a keyword, a field
/// name, a `use` path. The node carries its `display` members ([`node_display`]).
pub fn entity(state: &LspState, uri: &Url, position: Position) -> Result<Option<Value>> {
    let compiled = Compiled::new(state);
    let Some(id) = entity_under_cursor(&compiled, &state.key_of(uri), position) else {
        return Ok(None);
    };
    let answer = query::query(
        &state.view(),
        &QueryRequest {
            entity_id: id.as_str(),
            depth: Some(0),
            ..Default::default()
        },
    )
    .map_err(|refusal| failed(refusal.error.message))?;
    let mut document: Value =
        serde_json::from_str(&answer.into_value_and_notices().0).map_err(failed)?;
    let mut node = document["nodes"].get_mut(0).map(Value::take);
    if let Some(node) = node.as_mut() {
        node_display(node);
    }
    Ok(node)
}

/// `text` as a person reads it in the tree and the graph: through the display door (masked on its raw text, then
/// escaped, D-26), before the client cuts it to a card's width.
fn shown(text: &str) -> Value {
    Value::String(specforge_common::remedy::printable(text).to_string())
}

/// A field's value as the tree shows it on one line: a string itself, a list's items joined by `, `, any other value
/// as JSON, each part through the display door ([`shown`], `printable_json` for JSON).
fn shown_value(value: &Value) -> String {
    let one = |value: &Value| match value {
        Value::String(text) => specforge_common::remedy::printable(text).to_string(),
        Value::Null => String::new(),
        other => specforge_common::remedy::printable_json(other)
            .map(|json| json.to_string())
            .unwrap_or_default(),
    };
    match value {
        Value::Array(items) => items.iter().map(one).collect::<Vec<_>>().join(", "),
        other => one(other),
    }
}

/// `node` (a Graph Protocol node) with its display members beside its data (D-27(4)): `display` holds the id, the
/// kind, the title and each field as `[name, value]` a person reads, masked by the display door; `id`, `kind`,
/// `file`, `line` and `fields` stay data the client navigates by and sends back.
fn node_display(node: &mut Value) {
    let text = |member: &str| shown(node[member].as_str().unwrap_or_default());
    let fields: Vec<Value> = node["fields"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, value)| json!([shown(name), shown_value(value)]))
        .collect();
    let display = json!({
        "id": text("id"),
        "kind": text("kind"),
        "title": text("title"),
        "fields": fields,
    });
    node["display"] = display;
}

/// `edge` (a Graph Protocol edge) with its display members beside its data (D-27(4)): `display` holds the source,
/// the target and the label a person reads; `source`, `target` and `label` stay data the client matches nodes by.
fn edge_display(edge: &mut Value) {
    let text = |member: &str| shown(edge[member].as_str().unwrap_or_default());
    let display = json!({
        "source": text("source"),
        "target": text("target"),
        "label": text("label"),
    });
    edge["display"] = display;
}
