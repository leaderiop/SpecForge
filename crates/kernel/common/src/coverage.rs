//! An entity's coverage status (ADR 0216, ADR 0394 D5): what every read view
//! writes as `coverage_status`.

use serde::{Deserialize, Serialize};

/// An entity's coverage at a glance. The host answers it from the entity's
/// standing alone (`Standing::status`): `not_testable`, `exempt` or
/// `uncovered`. `covered` and `partial` stay in the published schema for
/// collected proof; the host never writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// It counts; at least one obligation, every one proven, and no test fails.
    Covered,
    /// It counts; some obligation is proven, or a test fails.
    Partial,
    /// It counts: the host writes it for every counting entity, whatever its
    /// tests say, since it judges no proof.
    Uncovered,
    /// Its kind is testable, but it owes no obligations and declares none,
    /// so it does not count.
    Exempt,
    /// Its kind is not testable, so it does not count, whatever it declares.
    NotTestable,
}

impl Status {
    /// It counts toward coverage: covered, partial or uncovered.
    pub fn counts(self) -> bool {
        matches!(self, Status::Covered | Status::Partial | Status::Uncovered)
    }
}

#[cfg(test)]
mod tests {
    use super::Status;

    const EVERY: [(Status, &str, bool); 5] = [
        (Status::Covered, "covered", true),
        (Status::Partial, "partial", true),
        (Status::Uncovered, "uncovered", true),
        (Status::Exempt, "exempt", false),
        (Status::NotTestable, "not_testable", false),
    ];

    #[test]
    fn a_status_is_written_as_its_snake_case_name() {
        for (status, name, _) in EVERY {
            assert_eq!(serde_json::to_value(status).unwrap(), name);
            assert_eq!(
                serde_json::from_value::<Status>(name.into()).unwrap(),
                status
            );
        }
    }

    #[test]
    fn covered_partial_and_uncovered_count() {
        for (status, _, counts) in EVERY {
            assert_eq!(status.counts(), counts, "{status:?}");
        }
    }
}
