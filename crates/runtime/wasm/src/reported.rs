//! The answers the host acts on (D-32(2), "Type them all"): what a pass reports, what a custom rule rules and what a
//! value checker finds. The runtime reads each whole, never masked where it decodes it, and types it here. What a
//! later step acts on is data: the entity a pass gives a value for or names, a field, a code, a span, the value it
//! gives, a checker's probes and what it carries to its next round; an id with a credential's shape is still the id
//! the graph holds. Data a person may see (a code, an id, a path, a value) is written through the data door, so no
//! control or bidirectional character reaches a terminal, and nothing is masked; the probes and the carry go back to
//! the guest and the host's own probes as written. The words a person or a model reads (a message, a help, a quoted
//! value, a pass's summary) are [`Prose`] or [`Summary`]: each reader writes them through the display door. A
//! container's `Debug` writes its prose through that door.

use std::fmt;

use serde_json::{Map, Value};
use specforge_common::remedy::{Prose, exact, hold_exact, hold_printable};
use specforge_protocol_types::{
    CheckFinding, CheckPlan, PassDiagnostic, PassOutput, PassSeverity, PassSpan, PassValue,
    PlannedItem, Probe, ValidatorVerdict,
};

/// `text` through the data door: each control and bidirectional character escaped, nothing masked.
fn data(text: String) -> String {
    exact(&text).into()
}

/// What a pass answered: its diagnostics, its summary and the values a compute pass gives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Passed {
    pub diagnostics: Vec<Noted>,
    pub summary: Summary,
    /// Each through the data door: the entity it is for and the field as the host admits them (ADR 0287), the
    /// value as a field holds it.
    pub values: Vec<PassValue>,
}

impl From<PassOutput> for Passed {
    fn from(output: PassOutput) -> Self {
        let PassOutput {
            diagnostics,
            summary,
            values,
        } = output;
        Passed {
            diagnostics: diagnostics.into_iter().map(Noted::from).collect(),
            summary: Summary(summary),
            values: values
                .into_iter()
                .map(
                    |PassValue {
                         entity,
                         field,
                         mut value,
                     }| {
                        hold_exact(&mut value, &[]);
                        PassValue {
                            entity: data(entity),
                            field: data(field),
                            value,
                        }
                    },
                )
                .collect(),
        }
    }
}

/// One diagnostic a pass reports: its code, severity, span and the entity it names, data; its message and its
/// suggestion, prose.
#[derive(Clone, PartialEq)]
pub struct Noted {
    pub code: String,
    pub severity: PassSeverity,
    pub message: Prose,
    pub span: Option<PassSpan>,
    pub suggestion: Option<Prose>,
    pub entity: Option<String>,
}

impl From<PassDiagnostic> for Noted {
    fn from(diagnostic: PassDiagnostic) -> Self {
        let PassDiagnostic {
            code,
            severity,
            message,
            span,
            suggestion,
            entity,
        } = diagnostic;
        Noted {
            code: data(code),
            severity,
            message: Prose::new(message),
            span: span.map(|span| PassSpan {
                file: data(span.file),
                ..span
            }),
            suggestion: suggestion.map(Prose::new),
            entity: entity.map(data),
        }
    }
}

impl fmt::Debug for Noted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Noted")
            .field("code", &self.code)
            .field("severity", &self.severity)
            .field("message", &self.message.printable())
            .field("span", &self.span)
            .field(
                "suggestion",
                &self.suggestion.as_ref().map(Prose::printable),
            )
            .field("entity", &self.entity)
            .finish()
    }
}

/// What a pass reports beside its diagnostics: its keys join the host's report of the pass, which a person reads.
/// Written only through the display door ([`Summary::printable`]).
#[derive(Clone, Default, PartialEq)]
pub struct Summary(Map<String, Value>);

impl Summary {
    /// The summary with every string and key held printable: the display door of untyped JSON.
    pub fn printable(&self) -> Map<String, Value> {
        let mut held = Value::Object(self.0.clone());
        hold_printable(&mut held, &[]);
        match held {
            Value::Object(members) => members,
            _ => Map::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.printable().fmt(f)
    }
}

/// What a custom rule's function answered: a pass, or a failure naming the field it is about (data) and quoting the
/// value it judged (prose).
#[derive(Clone, PartialEq)]
pub enum Ruled {
    Pass,
    Fail {
        field: Option<String>,
        value: Option<Prose>,
    },
}

impl From<ValidatorVerdict> for Ruled {
    fn from(verdict: ValidatorVerdict) -> Self {
        match verdict {
            ValidatorVerdict::Pass => Ruled::Pass,
            ValidatorVerdict::Fail { field, value } => Ruled::Fail {
                field: field.map(data),
                value: value.map(Prose::new),
            },
        }
    }
}

impl fmt::Debug for Ruled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ruled::Pass => f.write_str("Pass"),
            Ruled::Fail { field, value } => f
                .debug_struct("Fail")
                .field("field", field)
                .field("value", &value.as_ref().map(Prose::printable))
                .finish(),
        }
    }
}

/// What a value checker answered, in either phase: each item's findings, probes and carry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Checked {
    pub items: Vec<CheckedItem>,
}

impl From<CheckPlan> for Checked {
    fn from(plan: CheckPlan) -> Self {
        Checked {
            items: plan.items.into_iter().map(CheckedItem::from).collect(),
        }
    }
}

/// One item's answer: its id, the probes it asks the host to perform and what it carries to its next round, as
/// written (the host performs the probes and hands the carry back); its findings.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedItem {
    pub id: u32,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
    pub carry: Option<Value>,
}

impl From<PlannedItem> for CheckedItem {
    fn from(item: PlannedItem) -> Self {
        let PlannedItem {
            id,
            findings,
            probes,
            carry,
        } = item;
        CheckedItem {
            id,
            findings: findings.into_iter().map(Finding::from).collect(),
            probes,
            carry,
        }
    }
}

impl CheckedItem {
    /// The item as the host keeps it: each finding [`Finding::written`], the rest as written.
    pub fn written(self) -> PlannedItem {
        PlannedItem {
            id: self.id,
            findings: self.findings.into_iter().map(Finding::written).collect(),
            probes: self.probes,
            carry: self.carry,
        }
    }
}

/// What a checker finds about a value: its code and the byte range it names, data; its message and help, prose.
#[derive(Clone, PartialEq)]
pub struct Finding {
    pub code: String,
    pub message: Prose,
    pub help: Option<Prose>,
    pub at: Option<[usize; 2]>,
}

impl From<CheckFinding> for Finding {
    fn from(finding: CheckFinding) -> Self {
        let CheckFinding {
            code,
            message,
            help,
            at,
        } = finding;
        Finding {
            code: data(code),
            message: Prose::new(message),
            help: help.map(Prose::new),
            at,
        }
    }
}

impl Finding {
    /// The finding as the host keeps and reports it: its words written through the display door.
    pub fn written(self) -> CheckFinding {
        CheckFinding {
            code: self.code,
            message: self.message.printable().into(),
            help: self.help.map(|help| help.printable().into()),
            at: self.at,
        }
    }
}

impl fmt::Debug for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Finding")
            .field("code", &self.code)
            .field("message", &self.message.printable())
            .field("help", &self.help.as_ref().map(Prose::printable))
            .field("at", &self.at)
            .finish()
    }
}
