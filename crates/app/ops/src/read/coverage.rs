//! The coverage view: each entity's coverage status and declared intent,
//! read from its standing over the project view (ADR 0015, ADR 0394 D5).
//!
//! The MCP coverage tool, inspect's coverage, query and the review prompt read
//! it;
//! with no entity named it lists exactly the entities stats counts as
//! testable, so its rows and stats' numbers cannot disagree.

use serde::Serialize;
use specforge_common::coverage::Status;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_registry::{EntityRecord, Standing};

use crate::options::{Choice, OptionTable};
use crate::view::{EntityField, ProjectView, Select};
use crate::{Noticed, Refusal};

/// Which rows to list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoverageQuery<'q> {
    /// That entity alone, whether it counts toward coverage or not; one the
    /// graph lacks is refused.
    pub entity_id: Option<&'q str>,
    /// Only entities of this kind, with `entity_id` too. A kind the project
    /// does not know matches nothing and is an I020 notice.
    pub kind: Option<&'q str>,
    /// Only rows with this status.
    pub status: Option<Status>,
}

/// One entity's coverage row: its status and its declared intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageRow {
    pub entity_id: String,
    pub kind: String,
    /// Its coverage status ([`Standing::status`]).
    pub status: Status,
    /// How many obligations (`verify` statements) it declares: its standing's.
    pub obligations: usize,
}

impl CoverageRow {
    fn of(record: &EntityRecord, standing: &Standing) -> Self {
        CoverageRow {
            entity_id: record.id.clone(),
            kind: record.kind.clone(),
            status: standing.status(),
            obligations: standing.declared,
        }
    }

    /// One row as every surface writes it (`McpCoverageResult`):
    /// `entity_id`, `kind`, `status`, `declared`, `obligations`.
    pub fn document(&self) -> CoverageRowDocument {
        CoverageRowDocument {
            entity_id: specforge_common::remedy::Data(self.entity_id.clone()),
            kind: specforge_common::remedy::Data(self.kind.clone()),
            status: self.status,
            declared: self.declared(),
            obligations: self.obligations,
        }
    }

    /// It declares at least one obligation.
    pub fn declared(&self) -> bool {
        self.obligations > 0
    }
}

/// One row as every surface writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Shape)]
pub struct CoverageRowDocument {
    pub entity_id: Data<String>,
    pub kind: Data<String>,
    pub status: Status,
    pub declared: bool,
    pub obligations: usize,
}

/// The rows a query selects.
#[derive(Debug, Clone)]
pub struct CoverageOutcome {
    pub rows: Vec<CoverageRow>,
}

/// The coverage view. With no `entity_id` and no `status`: the entities that
/// count toward coverage ([`Status::counts`]), the ones stats counts as
/// testable. With `status`: the selected entities of that
/// status, named or not, so `exempt` and `not_testable` reach the entities
/// that do not count. With `entity_id` alone: that entity, whatever its
/// status. Narrowed by kind, in entity id order; one the graph lacks is
/// [`crate::view::not_found`] (E003). It reads no test report.
pub fn coverage(
    view: &ProjectView,
    query: &CoverageQuery,
) -> Result<Noticed<CoverageOutcome>, Refusal<EntityField>> {
    let selection = view.select(&Select {
        entity: query.entity_id,
        named_by: EntityField::EntityId,
        depth: None,
        kinds: query.kind.as_slice(),
    })?;
    // The entity alone, its selection at no hops: the request gave no depth.
    let selected = selection.selected(Some(0));
    let rows = view
        .entities()
        .iter()
        .filter(|(record, _)| selected.contains(&record.id))
        .map(|(record, standing)| CoverageRow::of(record, standing))
        .filter(|row| match query.status {
            Some(status) => row.status == status,
            None => selection.entity.is_some() || row.status.counts(),
        })
        .collect();
    Ok(Noticed::new(
        CoverageOutcome { rows },
        selection.into_notices(),
    ))
}

/// `specforge.coverage`'s `status_filter`: a coverage status as the
/// results spell it (its serialized form). A filter, so no default.
/// `covered` and `partial` stay for collected proof (ADR 0394 D5): the host
/// answers neither, so either filters every row out, and their help says so.
pub const STATUS: OptionTable<Status> = OptionTable {
    argument: "coverage status",
    choices: &[
        Choice {
            name: "covered",
            aliases: &[],
            help: "every obligation proven: collected proof, which the host never answers (ADR 0394 D5)",
            value: Status::Covered,
        },
        Choice {
            name: "partial",
            aliases: &[],
            help: "some obligation proven or a test failing: collected proof, which the host never answers",
            value: Status::Partial,
        },
        Choice {
            name: "uncovered",
            aliases: &[],
            help: "counts toward coverage, whatever its tests say: the host judges no proof",
            value: Status::Uncovered,
        },
        Choice {
            name: "exempt",
            aliases: &[],
            help: "does not count: a testable kind, owing and declaring no obligations",
            value: Status::Exempt,
        },
        Choice {
            name: "not_testable",
            aliases: &[],
            help: "does not count: its kind is not testable",
            value: Status::NotTestable,
        },
    ],
    default: None,
};

#[cfg(test)]
mod tests {
    use super::*;
    use specforge_test_macros::test as specforge_test;

    const ALL: [Status; 5] = [
        Status::Covered,
        Status::Partial,
        Status::Uncovered,
        Status::Exempt,
        Status::NotTestable,
    ];

    #[specforge_test(requirement = "FEATURE-025")]
    #[specforge_test(requirement = "FEATURE-064")]
    #[specforge_test(requirement = "FEATURE-130")]
    fn the_filter_names_are_the_written_statuses() {
        for status in ALL {
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                serde_json::Value::from(STATUS.name_of(status)),
                "the filter table and the document agree on {status:?}"
            );
        }
    }

    #[test]
    fn status_names_parse_and_others_are_refused_with_the_closest() {
        for status in ALL {
            assert_eq!(STATUS.parse(STATUS.name_of(status)), Ok(status));
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                STATUS.name_of(status),
                "the name is the serialized form"
            );
        }
        assert_eq!(STATUS.parse_optional(None), Ok(None), "a filter");
        let error = STATUS.parse("coverd").unwrap_err();
        assert_eq!(error.code, "invalid_input");
        assert_eq!(
            error.message,
            "Unknown coverage status: coverd. Expected: covered, partial, uncovered, exempt, not_testable"
        );
        assert_eq!(error.suggestion.as_deref(), Some("did you mean 'covered'?"));
    }
}
