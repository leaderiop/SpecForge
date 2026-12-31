//! `specforge://prompts/trace`: the dependency chain of a plan or of one
//! entity, and what in it owes proof.

use serde::Serialize;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_ops::read::plan::AgentPlan;
use specforge_ops::read::trace::{self, Ask, Gap, Target, TraceField, TraceRequest};

use crate::args::Arguments;
use crate::prompt::{CorePrompt, Prompted};
use crate::refusal::ArgumentOf;
use crate::tool::McpError;
use crate::tools::trace::every_is_not_offered;
use specforge_ops::Refusal;
use specforge_ops::view::EntityField;
use specforge_ops::view::ProjectView;

/// The trace prompt (`McpTracePromptResult`).
pub struct Prompt;

impl ArgumentOf<EntityField> for Prompt {
    fn argument(field: EntityField) -> Option<&'static str> {
        match field {
            EntityField::EntityId => Some("entity_id"),
        }
    }
}

impl ArgumentOf<TraceField> for Prompt {
    fn argument(field: TraceField) -> Option<&'static str> {
        match field {
            TraceField::EntityId => Some("entity_id"),
            TraceField::Plan => Some("plan"),
            // The prompt reads the reach: it takes no route, and traces within no entity.
            TraceField::Route | TraceField::In => None,
        }
    }
}

impl CorePrompt for Prompt {
    const NAME: &'static str = "specforge://prompts/trace";
    const DESCRIPTION: &'static str = "Identify traceability gaps for a plan";
    const SPEC: &'static str = "McpTracePromptResult";
    type Args = Args;
    type Payload = Payload;

    fn render(view: ProjectView<'_>, args: Args) -> Result<Prompted<Payload>, Box<McpError>> {
        render(view, args)
    }
}

/// The trace prompt's payload: the dependency chain of a plan or of one
/// entity, and what in it owes proof.
#[derive(Debug, Serialize, Shape)]
pub struct Payload {
    pub coverage_gaps: Vec<Gap>,
    pub owing_entities: Vec<Data<String>>,
    pub affected_entities: Vec<Data<String>>,
}

/// `specforge://prompts/trace`'s arguments.
#[derive(Debug, Arguments)]
pub struct Args {
    /// AgentPlan JSON ({"plan_id", "entries": [{"entity_id", "action"}]}) to check against the graph; not with entity_id
    plan: Option<AgentPlan>,
    /// Entity ID to trace when no plan is given
    entity_id: Option<String>,
}

fn render(view: ProjectView<'_>, args: Args) -> Result<Prompted<Payload>, Box<McpError>> {
    // A plan's entries, or the one entity, seed the trace; the gaps are the
    // plan's, or the entity's chain's missing links.
    let (seeds, coverage_gaps, subject) = match Ask::of(TraceRequest {
        entity: args.entity_id.as_deref(),
        plan: args.plan.as_ref(),
        ..TraceRequest::default()
    })
    .map_err(|refusal| Box::new(Prompt::refused(refusal)))?
    {
        Ask::Plan(plan) => {
            let outcome = specforge_ops::read::plan::check(&view, plan);
            let gaps = outcome.gaps.iter().map(Gap::from).collect();
            let resolved = outcome
                .resolved_entries
                .into_iter()
                .map(String::from)
                .collect();
            (resolved, gaps, "the plan".to_string())
        }
        Ask::Trace(Target::Entity(entity_id), _) => {
            // As the trace tool traces it: its chain and missing links.
            // ADR 0111 D6: the trace prompt's payload has no `_meta`, so it reports no notices.
            let (document, _unreported) = trace::chain(&view, entity_id)
                .map_err(|refusal: Refusal<EntityField>| Prompt::refused(refusal))?
                .into_value_and_notices();
            let gaps = document.trace.missing.iter().map(Gap::from).collect();
            (
                vec![entity_id.to_string()],
                gaps,
                format!("entity '{entity_id}'"),
            )
        }
        // The prompt takes no `in`: its request is never within an entity.
        Ask::Trace(Target::Every | Target::Within(_), _) => {
            return Err(every_is_not_offered("entity_id or plan"));
        }
    };

    // What the seeds' chains reach, and which of it owes proof.
    let affected = trace::affected(&view, seeds.iter().map(String::as_str))
        .map_err(|error| Box::new(McpError::from(error)))?;
    let payload = Payload {
        coverage_gaps,
        owing_entities: affected.owing.into_iter().map(Data).collect(),
        affected_entities: affected.entities.into_iter().map(Data).collect(),
    };

    let instruction = format!(
        "Trace the dependency chain for {}. \
         The data below shows all affected entities, the entities in the chain that count \
         (they owe proof; no test result is read), \
         and the links the chain or the plan is missing ('coverage_gaps'). \
         Check that the entities owing proof on critical paths have passing tests.",
        subject
    );

    Ok(Prompted {
        instruction,
        payload,
    })
}
