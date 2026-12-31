//! `specforge.inspect`: one entity's facts (`specforge_ops::read::inspect`), as
//! JSON. The tool renders the read view; it reads no edge, coverage row or
//! attribution itself (ADR 0015, section "Inspect").

use crate::target::View;
use crate::tool::{CoreTool, Effect, ReplySpec, ToolGroup};
use serde::Serialize;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_common::{DiagnosticList, SourceSpan};

use specforge_graph::{AnnotationJson, FieldJson, MethodJson, Obligation, VerdictJson};
use specforge_ops::read::inspect::{EntityCoverage, EntityFacts, JudgementJson, ValueCheckJson};
use std::collections::{BTreeMap, BTreeSet};

use crate::args::Arguments;
use crate::refusal::ArgumentOf;
use crate::reply::Answered;
use specforge_ops::view::EntityField;
use specforge_ops::view::ProjectView;

/// `specforge.inspect`'s arguments.
#[derive(Debug, Arguments)]
pub struct Args {
    /// Entity ID to inspect
    entity_id: String,
}

/// `specforge.inspect`'s reply: the one presenter of
/// an entity's facts as JSON.
#[derive(Debug, Serialize, Shape)]
pub struct Reply {
    entity_id: Data<String>,
    kind: Data<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    /// Its kind's testability, the standing the hover shows (ADR 0004
    /// D2-d).
    testable: bool,
    /// Whether it declares obligations.
    declared: bool,
    /// Whether its kind must declare obligations: why an `exempt` entity is
    /// exempt.
    obligated: bool,
    /// The extension that declares its kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    source_extension: Option<Data<String>>,
    source_span: SourceSpan,
    /// Where a collected fact is written in source, each place of it (ADR 0346); absent when it has none.
    /// `source_span` and `file` stay its store's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    located: Vec<SourceSpan>,
    /// The file it is written in, relative to the spec root.
    file: Data<String>,
    /// The revision of that file as the project was read (`sha256:<digest>`): what a later `specforge.edit` or
    /// `specforge.rename` names to be refused when the file has changed since (ADR 0289).
    revision: Data<String>,
    /// The statement the extension declares (headline and normative): a
    /// behavior's `contract`.
    #[serde(skip_serializing_if = "Option::is_none")]
    contract: Option<String>,
    /// Every field, whatever the kind names its text, as every output
    /// writes it (`FieldJson`).
    #[serde(serialize_with = "specforge_common::remedy::data_keys")]
    #[shape(as = BTreeMap<String, FieldJson>)]
    fields: BTreeMap<String, FieldJson>,
    /// The written paths of the fields and members in `fields` a compute pass gave (ADR 0287).
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    computed: BTreeSet<Data<String>>,
    /// Each annotated field's annotations, by its name (a block field's entry's by `outer.key`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(serialize_with = "specforge_common::remedy::data_keys")]
    #[shape(as = BTreeMap<String, Vec<AnnotationJson>>)]
    annotations: BTreeMap<String, Vec<AnnotationJson>>,
    /// Its methods, as the graph export writes them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    methods: Vec<MethodJson>,
    /// Its verdict statements, as the graph export writes them; absent when it has none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    verdicts: Vec<VerdictJson>,
    /// Where each judged rule that judges it stands (ADR 0290); absent when none does.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    judgements: Vec<JudgementJson>,
    /// One row per checker per checked value it holds (ADR 0336); absent when none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    checks: Vec<ValueCheckJson>,
    /// Its obligations, as the graph export writes them; absent when it declares none.
    #[serde(skip_serializing_if = "Option::is_none")]
    verify_declarations: Option<Vec<Obligation>>,
    referenced_by: Vec<Data<String>>,
    refers_to: Vec<Data<String>>,
    /// Its references in a fact scheme that name no fact (ADR 0327 D6): why they have no edge; absent when none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unheld: Vec<UnheldJson>,
    /// Its coverage status (ADR 0216), as `specforge.coverage`'s row says.
    coverage_status: specforge_common::coverage::Status,
    /// The diagnostics about the entity, in the shape `specforge.validate`
    /// reports them.
    diagnostics: DiagnosticList,
}

/// A reference in a fact scheme that names no fact: the field it is written in and the id, prose to a model (the
/// project holds nothing it names, D-33(4)).
#[derive(Debug, Serialize, Shape)]
#[shape(define = "UnheldJson")]
pub struct UnheldJson {
    field: Data<String>,
    id: String,
}

pub(crate) struct Tool;

impl ArgumentOf<EntityField> for Tool {
    fn argument(field: EntityField) -> Option<&'static str> {
        match field {
            EntityField::EntityId => Some("entity_id"),
        }
    }
}

impl CoreTool for Tool {
    const NAME: &'static str = "specforge.inspect";
    const DESCRIPTION: &'static str = "Get full detail for a specific entity";
    const EFFECT: Effect = Effect::Reads {
        group: ToolGroup::Navigation,
    };
    const SPEC: ReplySpec = ReplySpec::Type("McpInspectResult");
    const OPEN_VALUES: &'static [&'static str] =
        &["$.fields", "$.annotations", "$.verdicts[].members"];
    type Args = Args;
    type Input = View;
    type Returns = Answered<Reply>;

    fn call(view: ProjectView<'_>, args: Args) -> Answered<Reply> {
        let facts =
            specforge_ops::read::inspect::inspect(&view, &args.entity_id).map_err(Self::refused)?;
        let coverage = specforge_ops::read::inspect::coverage(&facts);
        Ok(Reply::of(&facts, &coverage, &view).into())
    }
}

impl Reply {
    fn of(facts: &EntityFacts, coverage: &EntityCoverage, view: &ProjectView<'_>) -> Self {
        let codes = view.registries().codes();
        let file = facts.node.source_span.file.to_string();
        let node = facts.node;
        let refs = &facts.references;
        let declared = facts.standing.declares_obligations();
        Reply {
            entity_id: Data(node.id.raw.to_string()),
            kind: Data(node.kind.raw.to_string()),
            title: node.title.as_ref().map(ToString::to_string),
            testable: facts.standing.testable,
            declared,
            obligated: facts.standing.obligated(),
            source_extension: facts
                .kind
                .map(|kind| kind.source_extension.to_string())
                .map(Data),
            source_span: node.source_span.clone(),
            located: node.located.clone(),
            revision: Data(specforge_ops::revision::of_file(view.project(), &file)),
            file: Data(file),
            contract: facts.headline.as_ref().map(ToString::to_string),
            fields: facts.members.fields.clone(),
            computed: facts
                .members
                .computed
                .clone()
                .into_iter()
                .map(Data)
                .collect(),
            annotations: facts.members.annotations.clone(),
            methods: facts.members.methods.clone(),
            verdicts: facts.members.verdicts.clone(),
            judgements: facts.judgements.iter().map(JudgementJson::of).collect(),
            checks: facts.checks.clone(),
            verify_declarations: declared.then(|| facts.obligations.to_vec()),
            referenced_by: refs
                .referenced_by()
                .into_iter()
                .map(String::from)
                .map(Data)
                .collect(),
            refers_to: refs
                .refers_to()
                .into_iter()
                .map(String::from)
                .map(Data)
                .collect(),
            unheld: node
                .unheld
                .iter()
                .map(|u| UnheldJson {
                    field: Data(u.field.to_string()),
                    id: u.id.clone(),
                })
                .collect(),
            coverage_status: coverage.status,
            // The diagnostics about the entity: those its data names it in,
            // else those inside its block (ADR 0016); never by its message.
            diagnostics: DiagnosticList::new(
                facts.diagnostics.iter().map(|d| (*d).clone()).collect(),
                codes,
            ),
        }
    }
}
