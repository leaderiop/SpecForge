//! The parity suite's accounting of a gsd-tools answer: every field it holds is compared with the twin's answer or
//! named with the reason the twin does not carry it.

use std::collections::BTreeSet;

use serde_json::Value;

/// Every field of a gsd-tools object is compared or named with the reason the twin does not carry it: a field
/// upstream adds fails here until a comparison reads it or a stated divergence names it.
pub fn accounted(what: &str, upstream: &Value, compared: &[&str], divergent: &[(&str, &str)]) {
    let fields: BTreeSet<&str> = upstream
        .as_object()
        .unwrap_or_else(|| panic!("{what} is an object"))
        .keys()
        .map(String::as_str)
        .collect();
    let named: BTreeSet<&str> = compared
        .iter()
        .copied()
        .chain(divergent.iter().map(|(field, _)| *field))
        .collect();
    assert_eq!(
        fields, named,
        "{what}: every field gsd-tools answers is compared or a stated divergence"
    );
    assert!(
        divergent.iter().all(|(_, reason)| !reason.is_empty()),
        "{what}: a divergence states its reason"
    );
}
