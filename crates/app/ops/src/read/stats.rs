//! `specforge stats` and `specforge.stats`: the project's statistics, one
//! operation over the project view (ADR 0015) whose outcome is the one
//! document both surfaces print (`McpStatsResult`, ADR 0052).

use crate::view::ProjectView;
use serde::Serialize;
use specforge_common::Counts;
use specforge_common::Diagnostic;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;

/// The project's statistics: what `specforge stats --format json` and
/// `specforge.stats` print.
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct Stats {
    /// Every entity of the graph.
    pub entity_count: usize,
    /// The entities of each kind, in kind order: every kind an entity is
    /// written with, counted once ([`ProjectView::entities_by_kind`]).
    pub entity_counts: Vec<KindCount>,
    pub edge_count: usize,
    /// Entities no edge links to another entity (CONTEXT.md "Unconnected
    /// entity").
    pub unconnected_count: usize,
    /// The entities that count toward coverage.
    pub testable_count: usize,
    /// Testable entities that declare at least one obligation.
    pub declared_count: usize,
    /// `declared_count` over `testable_count`, in percent (0 when nothing
    /// is testable): declared intent.
    pub declared_pct: f64,
    /// What the view's surface reports for the project, by severity
    /// ([`ProjectView::reported`]).
    pub diagnostic_summary: Counts,
}

/// One kind and how many of the graph's entities are written with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Shape)]
pub struct KindCount {
    pub kind: Data<String>,
    pub count: usize,
}

/// The project's statistics. The testable and declared counts are the
/// entity snapshot's standings ([`ProjectView::entities`]): testable
/// entities are those that count ([`Standing::counts`]: testable, and owing
/// or declaring obligations), so the exempt ones that declare nothing are
/// left out; stats reads no test report. The diagnostic counts are of what
/// the view's surface reports for the project ([`ProjectView::reported`]:
/// the CLI what `specforge check` reports, MCP that plus its surface
/// registration notices).
///
/// [`Standing::counts`]: specforge_registry::Standing::counts
pub fn stats(view: &ProjectView) -> Stats {
    tally(view, &view.reported())
}

fn tally(view: &ProjectView, diagnostics: &[Diagnostic]) -> Stats {
    let graph = view.graph();
    let entity_counts = view
        .entities_by_kind()
        .into_iter()
        .map(|(kind, count)| KindCount {
            kind: specforge_common::remedy::Data(kind.to_string()),
            count,
        })
        .collect();
    let counting = || {
        view.entities()
            .iter()
            .map(|(_, standing)| standing)
            .filter(|standing| standing.counts())
    };
    let testable_count = counting().count();
    let declared = counting()
        .filter(|standing| standing.declares_obligations())
        .count();

    let unconnected_count = view.connectivity().unconnected().count();

    let declared_pct = if testable_count > 0 {
        (declared as f64 / testable_count as f64) * 100.0
    } else {
        0.0
    };

    Stats {
        entity_count: graph.node_count(),
        entity_counts,
        edge_count: graph.edge_count(),
        unconnected_count,
        testable_count,
        declared_count: declared,
        declared_pct,
        diagnostic_summary: Counts::of(diagnostics),
    }
}
