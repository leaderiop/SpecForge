//! How far a moved bound or a changed check moves the schema's version (ADR 0285, ADR 0336).

use std::cmp::Ordering;

use specforge_emitter::SchemaCheck;
use specforge_protocol_types::Decimal;

use super::Bump;

/// A bound moved: removed, or moved the way that `loosens` it (`after` against `before`), is minor; set or tightened
/// is major (ADR 0285). Bounds are compared by value: as `i64`s when both are whole, which an `integer`'s bound past
/// 15 digits needs, else as decimals (ADR 0361); a bound neither reads is major.
pub(super) fn bound_bump(
    before: &Option<String>,
    after: &Option<String>,
    loosens: Ordering,
) -> Bump {
    let (Some(before), Some(after)) = (before.as_deref(), after.as_deref()) else {
        return if after.is_none() {
            Bump::Minor
        } else {
            Bump::Major
        };
    };
    let order = match (before.parse::<i64>(), after.parse::<i64>()) {
        (Ok(before), Ok(after)) => Some(after.cmp(&before)),
        _ => Decimal::parse(before)
            .ok()
            .zip(Decimal::parse(after).ok())
            .map(|(before, after)| after.cmp(&before)),
    };
    if order == Some(loosens) {
        Bump::Minor
    } else {
        Bump::Major
    }
}

/// Checks changed: only dropped is minor, only moved a patch, and any added or changed one is major: a document valid
/// before may now fail it.
pub(super) fn checks_bump(before: &Option<String>, after: &Option<String>) -> Bump {
    let read = |value: &Option<String>| -> Vec<SchemaCheck> {
        value
            .as_deref()
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default()
    };
    let (before, after) = (read(before), read(after));
    if after.iter().any(|check| !before.contains(check)) {
        Bump::Major
    } else if before.iter().any(|check| !after.contains(check)) {
        Bump::Minor
    } else {
        Bump::Patch
    }
}
