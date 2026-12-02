//! The analysis passes the host runs itself under `specforge analyze`.
//! Every other pass is an extension's (`specforge_project::passes`), named in
//! full as `<extension>:<pass>` (ADR 0002, as amended by ADR 0394).

use std::collections::HashMap;

use specforge_common::{Diagnostic, Severity, codes};
use specforge_graph::{Graph, Reading};
use specforge_registry::{FieldRegistry, KindRegistry, RegistryBuild};

/// Result of one analysis pass.
pub struct PassReport {
    pub name: &'static str,
    pub description: &'static str,
    pub findings: Vec<Diagnostic>,
    pub summary: serde_json::Value,
}

/// Built-in passes: the host runs `contracts`; every other pass is an
/// extension's.
pub const PASS_NAMES: &[&str] = &["contracts"];

// ── contracts ───────────────────────────────────────────────────────────────

/// `contracts` — contract coverage (RES-25).
///
/// An entity of a kind whose reference fields point at a kind an extension
/// declares a contract target (`contract_target`), and that holds none of
/// them, is reported as unconstrained. Reference existence is already checked
/// by the compiler (E003) and is not repeated here.
pub fn pass_contracts(
    graph: &Graph,
    kinds: &KindRegistry,
    fields: &FieldRegistry,
) -> (Vec<Diagnostic>, serde_json::Value) {
    let mut contract_fields: HashMap<&str, Vec<(&str, Reading)>> = HashMap::new();
    for (kind, field, entry) in fields.iter() {
        if !entry.field_type().is_reference() {
            continue;
        }
        // A reference to a contract kind (an extension declares which:
        // `contract_target`) is a contract obligation.
        if entry
            .declared()
            .target_kind
            .as_deref()
            .and_then(|t| kinds.get(t))
            .is_some_and(|kind| kind.declared.contract_target)
        {
            contract_fields
                .entry(kind)
                .or_default()
                .push((field, Reading::Declared(entry.form())));
        }
    }
    for fields in contract_fields.values_mut() {
        // Suggestions render this list — keep it registry-order-independent
        // (hardening-plan D4 / R-6).
        fields.sort_unstable_by_key(|(name, _)| *name);
    }

    let mut findings = Vec::new();
    let mut contract_entities = 0usize;
    let mut unconstrained = 0usize;
    let mut obligation_refs = 0usize;

    // Sorted node order: findings must not depend on HashMap seeding (R-6).
    let mut nodes: Vec<_> = graph.nodes();
    nodes.sort_by_key(|n| n.id.raw);
    for node in nodes {
        let Some(fields) = contract_fields.get(node.kind.raw.as_str()) else {
            continue;
        };
        let declared = fields
            .iter()
            .filter(|(name, reading)| {
                node.fields
                    .entries()
                    .iter()
                    .any(|e| e.key.as_str() == *name && !reading.references(e).is_empty())
            })
            .count();
        if declared > 0 {
            contract_entities += 1;
            obligation_refs += declared;
        } else {
            unconstrained += 1;
            findings.push(
                Diagnostic::graded(
                    codes::A010,
                    Severity::Info,
                    format!(
                        "{} '{}' declares no contract obligations",
                        node.kind.raw, node.id.raw
                    ),
                )
                .with_span(node.source_span.clone())
                .with_suggestion(format!(
                    "add a reference in one of its contract fields, those pointing at a kind marked `contract_target` (registered for '{}': {})",
                    node.kind.raw,
                    fields
                        .iter()
                        .map(|(name, _)| *name)
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            );
        }
    }

    let summary = serde_json::json!({
        "contract_entities": contract_entities,
        "unconstrained_entities": unconstrained,
        "obligation_references": obligation_refs,
    });
    (findings, summary)
}

/// Run one named built-in pass. Returns `None` for unknown pass names.
pub fn run_pass(graph: &Graph, registries: &RegistryBuild, pass: &str) -> Option<PassReport> {
    let (name, description, findings, summary) = match pass {
        "contracts" => {
            let (findings, summary) =
                pass_contracts(graph, registries.kinds(), registries.fields());
            (
                "contracts",
                "entities of a kind whose reference fields point at a kind an extension declares a contract target, holding none of them",
                findings,
                summary,
            )
        }
        _ => return None,
    };
    Some(PassReport {
        name,
        description,
        findings,
        summary,
    })
}
