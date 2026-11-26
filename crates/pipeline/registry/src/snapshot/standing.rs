//! How the obligation rule sees one entity (ADR 0019).

use crate::compilation::RegistryBuild;
use crate::entity::{EntityRecord, Exemption};

/// How the obligation rule sees one entity (ADR 0019): whether its kind is
/// testable, which rule requires its kind to declare obligations, what
/// exempts it whatever its kind, and how many it declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// Its kind is testable (its kind's registry entry says so). Nothing is
    /// testable by default, and accepting `verify` statements does not make
    /// a kind testable.
    pub testable: bool,
    /// The code of the `no_verify_statements` rule that applies to its kind
    /// (the first in code order), if any: its kind must declare obligations.
    pub rule: Option<String>,
    /// What exempts it from obligations of its own, if anything.
    pub exemption: Option<Exemption>,
    /// How many obligations (`verify` statements) it declares.
    pub declared: usize,
}

impl Standing {
    /// The one obligation rule: read from the record, the registry build and whether a collector writes its kind.
    pub fn of(record: &EntityRecord, registries: &RegistryBuild, collected: bool) -> Standing {
        Standing {
            testable: registries
                .kinds()
                .get(&record.kind)
                .is_some_and(|kind| kind.testable),
            rule: registries
                .rules()
                .verify_rule_for(&record.kind, collected)
                .map(|rule| rule.code().to_string()),
            exemption: record.exemption.clone(),
            declared: record.obligations.len(),
        }
    }

    /// Its kind must declare obligations (a rule applies to its kind).
    pub fn obligated(&self) -> bool {
        self.rule.is_some()
    }

    /// It owes obligations of its own: obligated, and nothing exempts it.
    /// `PassEntity::owes_none` is its negation.
    pub fn owes_obligations(&self) -> bool {
        self.rule.is_some() && self.exemption.is_none()
    }

    /// It declares at least one obligation (`verify` statement) of its own,
    /// whatever its kind owes: inspect's and the hover's "declared".
    pub fn declares_obligations(&self) -> bool {
        self.declared > 0
    }

    /// It counts toward coverage: its kind is testable, and it owes
    /// obligations or declares some. Every reader (inspect, the coverage
    /// view, its status, stats, the plan check) asks this.
    pub fn counts(&self) -> bool {
        self.testable && (self.owes_obligations() || self.declared > 0)
    }

    /// Its coverage status (ADR 0394 D5): not testable when its kind is not,
    /// exempt when it is testable and does not count, uncovered otherwise.
    /// The host proves nothing, so it never answers covered or partial.
    pub fn status(&self) -> specforge_coverage::Status {
        if !self.testable {
            specforge_coverage::Status::NotTestable
        } else if !self.counts() {
            specforge_coverage::Status::Exempt
        } else {
            specforge_coverage::Status::Uncovered
        }
    }

    /// The rule that reports it now: it owes obligations and declares none.
    pub fn reported_by(&self) -> Option<&str> {
        if self.owes_obligations() && self.declared == 0 {
            self.rule.as_deref()
        } else {
            None
        }
    }

    /// A verify stub fixes something here: it declares none, and either
    /// owes obligations (its stub fixes [`Self::reported_by`]) or is of a
    /// testable kind that nothing exempts. An exempt entity (a union, an
    /// `abstract` one, one whose kind accepts no `verify`) is offered none.
    pub fn wants_obligations(&self) -> bool {
        self.declared == 0 && self.exemption.is_none() && (self.rule.is_some() || self.testable)
    }
}
