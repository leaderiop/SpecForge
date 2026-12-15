use specforge_common::Sym;
use specforge_common::remedy::{Reader, printable};
use specforge_graph::{Graph, Node};
use std::collections::BTreeMap;
use std::fmt::{self, Write};

use crate::text;

use crate::diagram::{cluster_id, escape_dot};

/// Options controlling whole-graph DOT emission (C13-01): per-kind registry
/// styles (C13-00), a label toggle, kind filtering, and per-extension
/// subgraph clusters for the previous flat hairball.
#[derive(Debug, Clone, Copy)]
pub struct DotOptions<'a> {
    /// The Registry build the graph was built in: the kinds' `dot_shape`/`dot_color`/`dot_fillcolor`
    /// and declaring extension (when clustering), and each edge type's style.
    pub registries: &'a specforge_registry::RegistryBuild,
    /// Include node title labels (default true; `false` emits bare IDs).
    pub labels: bool,
    /// Wrap nodes in one `subgraph cluster_*` per declaring extension
    /// (needs the kinds; kinds absent from the registry stay top-level).
    pub cluster_by_extension: bool,
    /// Emit only nodes whose kind is listed (`None` = all kinds). Edges whose
    /// endpoints were filtered out are dropped with them.
    pub kind_filter: Option<&'a [String]>,
    /// Who reads the drawing (D-28(4)): a program draws each entity under its id; a model reads node ids generated in
    /// the graph's order (`n0`, `n1`, …), which its edges use, and each label through the display door, so no key
    /// reaches it and no two entities whose ids it would mask the same are drawn as one.
    pub reader: Reader,
}

impl Default for DotOptions<'_> {
    fn default() -> Self {
        Self {
            registries: crate::emit::no_extensions(),
            labels: true,
            cluster_by_extension: false,
            kind_filter: None,
            reader: Reader::Program,
        }
    }
}
pub fn emit_dot(graph: &Graph, options: &DotOptions<'_>) -> String {
    text::written(|out| {
        writeln!(out, "digraph specforge {{")?;
        writeln!(out, "  rankdir=LR;")?;
        writeln!(out, "  node [shape=box];")?;

        let kind_entry = |kind: &str| {
            options
                .registries
                .kinds()
                .iter()
                .find(|(name, _)| *name == kind)
                .map(|(_, e)| e)
        };
        let included = |node: &Node| {
            options
                .kind_filter
                .is_none_or(|f| f.iter().any(|k| k == node.kind.raw.as_str()))
        };
        // A model's node ids: each entity's place in the graph, then each edge end no entity holds.
        let generated: BTreeMap<Sym, String> = match options.reader {
            Reader::Program => BTreeMap::new(),
            Reader::Model => {
                let mut ends: Vec<Sym> = graph.nodes().iter().map(|node| node.id.raw).collect();
                for edge in graph.edges() {
                    for end in [edge.source, edge.target] {
                        if graph.node(end.as_str()).is_none() && !ends.contains(&end) {
                            ends.push(end);
                        }
                    }
                }
                ends.into_iter()
                    .enumerate()
                    .map(|(at, end)| (end, format!("n{at}")))
                    .collect()
            }
        };
        // How the drawing names an entity, and writes a label.
        let id = |raw: Sym| match generated.get(&raw) {
            Some(generated) => generated.clone(),
            None => escape_dot(raw.as_str()),
        };
        let label = |text: &str| match options.reader {
            Reader::Program => escape_dot(text),
            Reader::Model => escape_dot(&printable(text).to_string()),
        };
        let write_node = |out: &mut String, node: &Node, indent: &str| -> fmt::Result {
            let mut style = String::new();
            if let Some(entry) = kind_entry(node.kind.raw.as_str()) {
                if let Some(shape) = &entry.declared.dot_shape {
                    style.push_str(&format!(" shape=\"{}\"", escape_dot(shape)));
                }
                if let Some(color) = &entry.declared.dot_color {
                    style.push_str(&format!(" color=\"{}\"", escape_dot(color)));
                }
                if let Some(fill) = &entry.declared.dot_fillcolor {
                    style.push_str(&format!(" fillcolor=\"{}\"", escape_dot(fill)));
                    style.push_str(" style=\"filled\"");
                }
            }
            let written = if options.labels {
                match &node.title {
                    Some(title) => format!("{}\\n{}", label(node.id.raw.as_str()), label(title)),
                    None => label(node.id.raw.as_str()),
                }
            } else {
                label(node.id.raw.as_str())
            };
            writeln!(
                out,
                "{indent}\"{}\" [label=\"{}\"{}];",
                id(node.id.raw),
                written,
                style
            )?;
            Ok(())
        };

        if options.cluster_by_extension {
            let mut clusters: BTreeMap<&str, Vec<&Node>> = BTreeMap::new();
            let mut top_level: Vec<&Node> = Vec::new();
            for node in graph.nodes() {
                if !included(node) {
                    continue;
                }
                match kind_entry(node.kind.raw.as_str()).map(|e| e.source_extension.as_str()) {
                    Some(ext) => clusters.entry(ext).or_default().push(node),
                    None => top_level.push(node),
                }
            }
            for node in top_level {
                write_node(out, node, "  ")?;
            }
            for (ext, nodes) in clusters {
                let cluster_id = cluster_id(ext);
                writeln!(out)?;
                writeln!(out, "  subgraph cluster_{cluster_id} {{")?;
                let ext = match options.reader {
                    Reader::Program => ext.to_string(),
                    Reader::Model => label(ext),
                };
                writeln!(out, "    label=\"{ext}\";")?;
                for node in nodes {
                    write_node(out, node, "    ")?;
                }
                writeln!(out, "  }}")?;
            }
        } else {
            for node in graph.nodes() {
                if included(node) {
                    write_node(out, node, "  ")?;
                }
            }
        }

        // A model's edge end no entity holds is drawn with its masked id as its label.
        for (raw, generated) in &generated {
            if graph.node(raw.as_str()).is_none() {
                writeln!(
                    out,
                    "  \"{generated}\" [label=\"{}\"];",
                    label(raw.as_str())
                )?;
            }
        }

        let mut edges: Vec<_> = graph.edges().to_vec();
        edges.sort_by(|a, b| {
            (&a.source, &a.target, &a.label).cmp(&(&b.source, &b.target, &b.label))
        });

        for edge in &edges {
            let keep = graph.node(edge.source.as_str()).is_none_or(included)
                && graph.node(edge.target.as_str()).is_none_or(included);
            if !keep {
                continue;
            }
            // The edge type the source's kind writes through this label declares its style.
            let declared = graph
                .node(edge.source.as_str())
                .and_then(|n| {
                    options
                        .registries
                        .edges()
                        .written_by(n.kind.raw.as_str(), edge.label.as_str())
                })
                .and_then(|entry| entry.declared());
            let mut style = String::new();
            for (name, value) in [
                ("style", declared.and_then(|d| d.edge_style.as_ref())),
                ("color", declared.and_then(|d| d.edge_color.as_ref())),
                (
                    "arrowhead",
                    declared.and_then(|d| d.edge_arrowhead.as_ref()),
                ),
            ] {
                if let Some(value) = value {
                    style.push_str(&format!(" {name}=\"{}\"", escape_dot(value)));
                }
            }
            writeln!(
                out,
                "  \"{}\" -> \"{}\" [label=\"{}\"{}];",
                id(edge.source),
                id(edge.target),
                label(edge.label.as_str()),
                style
            )?;
        }

        writeln!(out, "}}")?;
        Ok(())
    })
}

#[cfg(test)]
mod dot_escape_tests {
    use super::*;
    use specforge_common::{SourceSpan, Sym};
    use specforge_graph::{EntityId, EntityKind, FieldMap, Node};

    #[test]
    fn hostile_title_cannot_break_the_dot_statement() {
        let mut graph = Graph::new();
        let mut fields = FieldMap::new();
        fields.push(
            Sym::new("description"),
            specforge_parser::FieldValue::String("}\"; evil | ".to_string()),
        );
        graph.add_node(Node {
            id: EntityId {
                raw: Sym::new("evil\"; hack"),
            },
            kind: EntityKind {
                raw: Sym::new("behavior"),
            },
            scope: None,
            unheld: Vec::new(),
            located: Vec::new(),
            dangling: Vec::new(),
            title: Some("}\"; hack graph".to_string()),
            fields,
            source_span: SourceSpan {
                file: Sym::new("t.spec"),
                start_line: 1,
                start_col: 1,
                end_line: 1,
                end_col: 1,
            },
            methods: Vec::new(),
            obligations: Vec::new(),
            verdicts: Vec::new(),
        });
        let dot = emit_dot(&graph, &DotOptions::default());
        let node_stmts = dot
            .lines()
            .filter(|l| l.trim_start().starts_with('"'))
            .count();
        assert_eq!(
            node_stmts, 1,
            "hostile strings must not split statements: {dot}"
        );
        assert!(
            dot.contains("\\\";"),
            "embedded quote must be escaped: {dot}"
        );
        assert!(
            dot.contains("\\n}"),
            "embedded newline must be escaped: {dot}"
        );
    }
}
