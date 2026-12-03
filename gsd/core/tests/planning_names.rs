//! Own text names no GSD file (ADR 0332 D8): no own span of an asset, and no agent's recording section, names one
//! outside an upstream quote. Kept spans are upstream's text, and so is a span that waits for its re-port (`resync`):
//! the previous tracked release's text, read again when the re-port rewrites it.

#[path = "common/asset_code.rs"]
mod asset_code;
#[path = "common/command_word.rs"]
mod command_word;
#[path = "common/files.rs"]
mod files;
#[path = "common/ledger.rs"]
mod ledger;
#[path = "common/planning_names.rs"]
mod planning_names;
#[path = "common/port_map.rs"]
mod port_map;
#[path = "common/specforge_only.rs"]
mod specforge_only;

use port_map::Span;

#[test]
fn no_own_span_names_a_gsd_file() {
    let mut hits = Vec::new();
    let lock = port_map::lock_rows();
    for asset in port_map::assets() {
        let body = port_map::asset_body(&asset).join("\n");
        // The lock lists an asset's spans in the map's order, and its group cell says which wait for their re-port.
        let waits = lock
            .iter()
            .filter(|r| r.asset == asset)
            .map(|r| r.group == "resync");
        let own: Vec<std::ops::Range<usize>> = port_map::map(&asset)
            .into_iter()
            .zip(waits)
            .filter_map(|(span, waits)| match span {
                Span::Own { asset, .. } if !waits => Some(asset),
                Span::Own { .. } | Span::Kept { .. } => None,
            })
            .collect();
        hits.extend(planning_names::hits(&asset, &body, |n| {
            own.iter().any(|r| r.contains(&n))
        }));
    }
    for agent in gsd_core::agents::roster::AGENTS {
        let own = gsd_core::agents::after_body(agent.id);
        hits.extend(planning_names::hits(
            &format!("agent:{}", agent.id),
            &own,
            |_| true,
        ));
    }
    planning_names::assert_none(&hits);
}
