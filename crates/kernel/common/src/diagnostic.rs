use crate::SourceSpan;
use specforge_diagnostics::{Code, GradedCode, Level};
use std::borrow::Cow;

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    crate::shape::Shape,
)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    /// The severity a diagnostic of `code` has: its catalogued level.
    pub const fn of(code: Code) -> Severity {
        match code.level() {
            Level::Error => Severity::Error,
            Level::Warning => Severity::Warning,
            Level::Info => Severity::Info,
            // `Code::catalogued` refuses it: a pass-graded code is a
            // `GradedCode`.
            Level::SetByPass => panic!("a Code never has a level set by its pass"),
        }
    }
}

/// A compiler message. Built from a code ([`Diagnostic::new`],
/// [`Diagnostic::graded`]), or, where a code arrives as text,
/// [`Diagnostic::untyped`]; never as a struct literal outside this crate
/// (`#[non_exhaustive]`), so no site chooses a severity for a core code.
///
/// ```compile_fail,E0639
/// let d = specforge_common::Diagnostic {
///     code: "W112".into(),
///     severity: specforge_common::Severity::Error,
///     message: String::new(),
///     span: None,
///     suggestion: None,
///     data: None,
///     origin: None,
///     machine: false,
/// };
/// ```
#[non_exhaustive]
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, crate::shape::Shape,
)]
pub struct Diagnostic {
    pub code: String,
    /// The code's catalogued level when built; the project's report may raise it (a preset raises
    /// a code, or drop it while a setting gates it off), and a surface's strict after that, and
    /// nothing else changes it.
    pub severity: Severity,
    /// What is wrong, terminal-safe ([`DiagnosticText`]).
    pub message: DiagnosticText,
    pub span: Option<SourceSpan>,
    /// How to fix it (the help), terminal-safe ([`DiagnosticText`]).
    pub suggestion: Option<DiagnosticText>,
    /// What the diagnostic is about, typed, for the consumers that act on
    /// it (the LSP's quick fixes) — so none of them parses `message`, which
    /// is presentation. Absent for most diagnostics, and then serialized
    /// not at all. Boxed so a diagnostic without one stays small (it is
    /// the error type of many `Result`s).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Box<DiagnosticData>>,
    /// The extension that reported this diagnostic (a rule's or a pass's
    /// declaring extension); `None` for the host's own. Presentation titles
    /// and explains a code only for its owner (`specforge_diagnostics::describes`),
    /// so a kept finding whose code the extension may not use (W150) is never
    /// described as another owner's. Serialized only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// This machine decided it (its approvals, its network or its journal), not the project (ADR 0337 D7): `--strict`
    /// never promotes it, and the gate's warning baseline never counts it. Set from its code's catalog entry, or
    /// the extension's `CodeDescriptor.machine`; serialized only when set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub machine: bool,
}

/// A diagnostic's text (its message, its help): terminal-safe from the moment it is set, whoever sets it (a builder,
/// an extension's report, a diagnostic read back from JSON). Each credential it holds is masked on the raw text, then
/// every control character but a line feed and a tab (ESC, the rest of C0, DEL, C1) and every bidirectional control
/// is written as its escape ([`crate::remedy::printable_lines`]), so every sink (a human renderer, `--format json`,
/// MCP, an editor) carries the same harmless text: none can show a key, colour a terminal, move its cursor, set its
/// title or reorder what is shown. A line break the text lays out stays one; every human renderer prints a line after
/// the first indented under its diagnostic, so none starts a line of its own (`error[...]` at column 0). Escaping
/// always masks (D-25), whoever wrote the text (`specforge.json` or a `.spec` file), and text built from a value
/// already shown through an escape is masked again to no effect.
/// Made only through `From`, which masks and escapes; read as a `str`. Idempotent: text already held is kept as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DiagnosticText(String);

impl DiagnosticText {
    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The text, owned.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl From<String> for DiagnosticText {
    fn from(text: String) -> Self {
        match crate::remedy::escaped(&text, true) {
            Cow::Borrowed(_) => DiagnosticText(text),
            Cow::Owned(held) => DiagnosticText(held),
        }
    }
}

/// A diagnostic's text is escaped as it is set, so it compares with text written printable.
impl PartialEq<crate::remedy::Escaped> for DiagnosticText {
    fn eq(&self, other: &crate::remedy::Escaped) -> bool {
        *other == *self.as_str()
    }
}

impl PartialEq<DiagnosticText> for crate::remedy::Escaped {
    fn eq(&self, other: &DiagnosticText) -> bool {
        *self == *other.as_str()
    }
}

impl From<&str> for DiagnosticText {
    fn from(text: &str) -> Self {
        DiagnosticText::from(text.to_string())
    }
}

impl From<&String> for DiagnosticText {
    fn from(text: &String) -> Self {
        DiagnosticText::from(text.as_str())
    }
}

impl From<Cow<'_, str>> for DiagnosticText {
    fn from(text: Cow<'_, str>) -> Self {
        DiagnosticText::from(text.into_owned())
    }
}

impl From<DiagnosticText> for String {
    fn from(text: DiagnosticText) -> Self {
        text.0
    }
}

impl std::ops::Deref for DiagnosticText {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for DiagnosticText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::borrow::Borrow<str> for DiagnosticText {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for DiagnosticText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self.0.as_str(), f)
    }
}

impl PartialEq<str> for DiagnosticText {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for DiagnosticText {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for DiagnosticText {
    fn eq(&self, other: &String) -> bool {
        &self.0 == other
    }
}

impl PartialEq<DiagnosticText> for str {
    fn eq(&self, other: &DiagnosticText) -> bool {
        self == other.0
    }
}

impl PartialEq<DiagnosticText> for &str {
    fn eq(&self, other: &DiagnosticText) -> bool {
        *self == other.0
    }
}

impl PartialEq<DiagnosticText> for String {
    fn eq(&self, other: &DiagnosticText) -> bool {
        *self == other.0
    }
}

impl PartialEq<Cow<'_, str>> for DiagnosticText {
    fn eq(&self, other: &Cow<'_, str>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<DiagnosticText> for Cow<'_, str> {
    fn eq(&self, other: &DiagnosticText) -> bool {
        *self == other.0
    }
}

impl serde::Serialize for DiagnosticText {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

/// Read back escaped: a diagnostic another program wrote is as safe as one built here.
impl<'de> serde::Deserialize<'de> for DiagnosticText {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(DiagnosticText::from)
    }
}

impl crate::shape::Shape for DiagnosticText {
    fn body(_defs: &mut crate::shape::Definitions) -> serde_json::Value {
        serde_json::json!({"type": "string"})
    }
}

/// A diagnostic's structured payload: the values its message names, as
/// data, each member typed where it is made (D-29(3)): an id, a path, a name a fix acts on is data, exact to a model;
/// a custom rule's error is prose. Serialized with a `kind` tag (`{"kind": "unresolved_reference",
/// …}`); a variant exists only for a diagnostic some consumer acts on.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, crate::shape::Shape,
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiagnosticData {
    /// E003: `entity`'s reference field `field` names `target`, which no
    /// entity declares. `did_you_mean` is the closest declared id, when one
    /// is close enough to suggest. `candidates` are the entities that bear the written
    /// name or path outside the holder's scope chain, or all that a scope field's
    /// short form matches (ADR 0284), each spelled as the holder writes it: one fix
    /// each; empty (and not serialized) when there are none. `target` is prose to a model, as the message that quotes
    /// it is: the project holds nothing it names, so it may be any text (D-33(4)).
    UnresolvedReference {
        target: String,
        #[serde(serialize_with = "crate::remedy::data")]
        #[shape(as = String)]
        entity: String,
        #[serde(serialize_with = "crate::remedy::data")]
        #[shape(as = String)]
        field: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            serialize_with = "crate::remedy::data"
        )]
        #[shape(as = Option<String>)]
        did_you_mean: Option<String>,
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            serialize_with = "crate::remedy::data"
        )]
        #[shape(as = Vec<String>)]
        candidates: Vec<String>,
    },
    /// E025: a `use` import names `path`, which resolves to no `.spec`
    /// file, so it is prose to a model (D-33(4)). `did_you_mean` is the closest known path, when one is close.
    UnresolvedImport {
        path: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            serialize_with = "crate::remedy::data"
        )]
        #[shape(as = Option<String>)]
        did_you_mean: Option<String>,
    },
    /// E013, E026: `keyword` — an entity id, or an extension's kind
    /// keyword — collides with a keyword the grammar or an earlier
    /// extension already owns.
    ShadowedKeyword {
        #[serde(serialize_with = "crate::remedy::data")]
        #[shape(as = String)]
        keyword: String,
    },
    /// W061: the entities of a reference cycle, in path order (the first
    /// one repeated last, closing the cycle).
    ReferenceCycle {
        #[serde(serialize_with = "crate::remedy::data")]
        #[shape(as = Vec<String>)]
        path: Vec<String>,
    },
    /// A diagnostic about `entity` that its span cannot name: an extension
    /// pass's (the pass named it), or one the graph build reports about a
    /// declaration (E002, W060, E076, E081, I005), whether or not the graph
    /// holds that block.
    Subject {
        #[serde(serialize_with = "crate::remedy::data")]
        #[shape(as = String)]
        entity: String,
    },
    /// W148: the custom rule `rule`'s `function` failed on these entities
    /// during one check, so they were not checked: every failure, entities
    /// by id (the message names only how many and the first).
    CustomRuleFailures {
        #[serde(serialize_with = "crate::remedy::data")]
        #[shape(as = String)]
        rule: String,
        #[serde(serialize_with = "crate::remedy::data")]
        #[shape(as = String)]
        function: String,
        failures: Vec<CustomRuleFailure>,
    },
}

/// One entity a custom rule's function failed on, with the call's error: the entity by id (data), the error the
/// guest wrote (prose, which may quote the value it failed on, D-29(3)).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, crate::shape::Shape,
)]
pub struct CustomRuleFailure {
    #[serde(serialize_with = "crate::remedy::data")]
    #[shape(as = String)]
    pub entity: String,
    pub error: String,
}

impl DiagnosticData {
    /// The entities the payload says the diagnostic is about, each once,
    /// in the payload's order: an unresolved reference's holder, a cycle's
    /// entities, a declaration's or a pass diagnostic's subject, the entities a custom rule
    /// could not check. None for the others.
    /// Navigation attributes a diagnostic from these, never its message.
    pub fn entities(&self) -> Vec<&str> {
        let mut entities: Vec<&str> = Vec::new();
        let named: Vec<&str> = match self {
            DiagnosticData::UnresolvedReference { entity, .. }
            | DiagnosticData::Subject { entity } => vec![entity.as_str()],
            DiagnosticData::ReferenceCycle { path } => path.iter().map(String::as_str).collect(),
            DiagnosticData::CustomRuleFailures { failures, .. } => {
                failures.iter().map(|f| f.entity.as_str()).collect()
            }
            DiagnosticData::UnresolvedImport { .. } | DiagnosticData::ShadowedKeyword { .. } => {
                Vec::new()
            }
        };
        for entity in named {
            if !entities.contains(&entity) {
                entities.push(entity);
            }
        }
        entities
    }
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Severity::Error => write!(f, "error"),
            Severity::Warning => write!(f, "warning"),
            Severity::Info => write!(f, "info"),
        }
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}: {}", self.severity, self.code, self.message)
    }
}

impl Diagnostic {
    /// A diagnostic of a core code, at the code's catalogued level:
    /// `Diagnostic::new(codes::W112, message)` is a warning.
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        let mut diagnostic = Self::untyped(code.id(), Severity::of(code), message);
        diagnostic.machine = code.machine();
        diagnostic
    }

    /// An analyze finding (`A###`) at the severity its pass grades it.
    pub fn graded(code: GradedCode, severity: Severity, message: impl Into<String>) -> Self {
        Self::untyped(code.id(), severity, message)
    }

    /// A diagnostic whose code arrives as text: an extension's rule or pass
    /// code, an `OpError` turned back into a diagnostic, or a test's
    /// fixture. Host source names its own codes through `codes::*` and
    /// builds with [`Diagnostic::new`] or [`Diagnostic::graded`] instead.
    pub fn untyped(
        code: impl Into<String>,
        severity: Severity,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity,
            message: DiagnosticText::from(message.into()),
            span: None,
            suggestion: None,
            data: None,
            origin: None,
            machine: false,
        }
    }

    /// A diagnostic an extension reported (a rule's or a pass's), as the
    /// extension gave it: its code and severity are kept, and it names
    /// `extension` as its origin, so that presentation never describes the
    /// code as its catalog owner's when the extension may not use it (W150).
    pub fn from_extension(
        extension: impl Into<String>,
        code: impl Into<String>,
        severity: Severity,
        message: impl Into<String>,
    ) -> Self {
        let mut diagnostic = Self::untyped(code, severity, message);
        diagnostic.origin = Some(extension.into());
        diagnostic
    }

    /// The extension that reported this diagnostic; `None` for the host's own.
    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }

    /// The entity an extension's pass named as this diagnostic's subject (ADR 0302).
    pub fn subject(&self) -> Option<&str> {
        match self.data.as_deref() {
            Some(DiagnosticData::Subject { entity }) => Some(entity),
            _ => None,
        }
    }

    /// Mark it decided by this machine, not the project (an extension code's `CodeDescriptor.machine`).
    pub fn decided_by_machine(mut self, machine: bool) -> Self {
        self.machine = machine;
        self
    }

    /// Whether this diagnostic is of `code`.
    pub fn is(&self, code: Code) -> bool {
        code.matches(&self.code)
    }

    pub fn with_span(mut self, span: SourceSpan) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestion = Some(DiagnosticText::from(suggestion.into()));
        self
    }

    pub fn with_data(mut self, data: DiagnosticData) -> Self {
        self.data = Some(Box::new(data));
        self
    }

    /// Where a diagnostic about entities sits when it has no span: at the span `span_of` gives
    /// the first entity its data names ([`DiagnosticData::entities`]) that `span_of` knows
    /// (ADR 0227). One with a span, without data, or whose data names no entity `span_of`
    /// knows is unchanged (a project-level diagnostic).
    pub fn placed_at_subject(mut self, span_of: impl Fn(&str) -> Option<SourceSpan>) -> Self {
        if self.span.is_none() {
            self.span = self
                .data
                .as_deref()
                .and_then(|data| data.entities().into_iter().find_map(&span_of));
        }
        self
    }

    /// Returns true if this diagnostic is an error.
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

/// Extension trait for collections of diagnostics.
pub trait DiagnosticsExt {
    /// Returns true if the collection contains at least one error-severity diagnostic.
    fn has_errors(&self) -> bool;

    /// Returns the number of error-severity diagnostics.
    fn error_count(&self) -> usize;
}

impl DiagnosticsExt for Vec<Diagnostic> {
    fn has_errors(&self) -> bool {
        self.iter().any(|d| d.is_error())
    }

    fn error_count(&self) -> usize {
        self.iter().filter(|d| d.is_error()).count()
    }
}

impl DiagnosticsExt for [Diagnostic] {
    fn has_errors(&self) -> bool {
        self.iter().any(|d| d.is_error())
    }

    fn error_count(&self) -> usize {
        self.iter().filter(|d| d.is_error()).count()
    }
}
