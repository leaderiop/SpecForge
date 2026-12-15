use crate::target::Project;
use crate::tool::{CoreTool, Effect, ReplySpec, WriteHints};
use serde::Serialize;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_ops::read::infer::{
    self, EndStatus, Recorded, SessionAction, SessionField, SessionOutcome, SessionStatus,
    SessionStep,
};

use crate::args::Arguments;
use crate::mutation::{Mutated, Mutation, MutationArgs, MutationReply, NoDiagnostics, Written};
use crate::refusal::ArgumentOf;
use crate::target::ProjectRef;
use crate::tool::{ErrorCode, McpError};

/// `specforge.infer_session`'s arguments.
#[derive(Debug, Arguments)]
pub struct Args {
    /// Session action to perform
    #[arg(choice = infer::SESSION_ACTION)]
    action: String,
    /// Agent identifier (for start; refused on another action)
    agent: Option<String>,
    /// Source directories to scan (for start; refused on another action)
    source_roots: Option<Vec<String>>,
    /// Relative path to analyzed file (for mark_analyzed; refused on another action)
    source_file: Option<String>,
    /// Entity IDs produced from the file (for mark_analyzed; refused on another action)
    entities_produced: Vec<String>,
    /// Session ID to end (for end; refused on another action)
    session_id: Option<String>,
    /// Final status (for end; refused on another action)
    #[arg(choice = infer::END_STATUS)]
    status: EndStatus,
}

impl MutationArgs for Args {
    fn previews(&self) -> bool {
        false
    }
}

impl MutationReply for Reply {
    type After = NoDiagnostics;
}

/// `specforge.infer_session`'s reply: one step's
/// outcome. The three steps share their keys, so it is one struct.
#[derive(Debug, Serialize, Shape)]
pub struct Reply {
    /// `active` (started), `recorded` (a file marked) or the status the
    /// session ended with.
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<Data<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_file: Option<Data<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entities_produced: Option<Vec<Data<String>>>,
}

/// `specforge.infer_session`: one step of an inference session
/// (`specforge_ops::read::infer::session`), which writes `specforge-infer.json`.
pub(crate) struct Tool;

impl ArgumentOf<SessionField> for Tool {
    fn argument(field: SessionField) -> Option<&'static str> {
        match field {
            SessionField::SourceRoots => Some("source_roots"),
            SessionField::SourceFile => Some("source_file"),
            SessionField::SessionId => Some("session_id"),
        }
    }
}

impl CoreTool for Tool {
    const NAME: &'static str = "specforge.infer_session";
    const DESCRIPTION: &'static str =
        "Manage inference sessions: start a new session, mark files as analyzed, or end a session";
    const EFFECT: Effect = Effect::Mutates {
        hints: WriteHints {
            destructive: true,
            idempotent: false,
            open_world: false,
        },
    };
    const SPEC: ReplySpec = ReplySpec::Type("McpInferSessionResult");
    type Args = Args;
    type Input = Project;
    type Returns = Mutation<Reply>;

    fn call(project: ProjectRef<'_>, args: Args) -> Mutation<Reply> {
        let step = step(&args)?;
        let SessionOutcome { recorded, writes } = infer::session(
            &project.view(),
            &infer::SessionRequest {
                step,
                caller: project.caller(),
            },
        )
        .map_err(Self::failed)?;
        let written = match &recorded {
            Recorded::Marked { entities, .. } => {
                Written::of(writes).with_entities(entities.clone())
            }
            _ => Written::of(writes),
        };
        Ok(Mutated::new(reply(&recorded), written))
    }
}

/// The step `args` asks for, or the refusal of the arguments.
fn step(args: &Args) -> Result<SessionStep<'_>, Box<McpError>> {
    let action = infer::SESSION_ACTION
        .parse(&args.action)
        .map_err(|error| Box::new(McpError::from(error).with_argument("action")))?;
    foreign(args, action)?;
    Ok(match action {
        SessionAction::Start => SessionStep::Start {
            agent: args.agent.as_deref(),
            source_roots: args.source_roots.as_deref(),
        },
        SessionAction::MarkAnalyzed => SessionStep::MarkAnalyzed {
            source_file: required(&args.source_file, "source_file")?,
            entities: &args.entities_produced,
        },
        SessionAction::End => SessionStep::End {
            session_id: required(&args.session_id, "session_id")?,
            status: args.status,
        },
    })
}

/// The first argument given that belongs to another action than `action`, refused on it.
fn foreign(args: &Args, action: SessionAction) -> Result<(), Box<McpError>> {
    // shortcut: an explicit [] for `entities_produced` on another action passes, it carries nothing.
    let given = [
        ("agent", SessionAction::Start, args.agent.is_some()),
        (
            "source_roots",
            SessionAction::Start,
            args.source_roots.is_some(),
        ),
        (
            "source_file",
            SessionAction::MarkAnalyzed,
            args.source_file.is_some(),
        ),
        (
            "entities_produced",
            SessionAction::MarkAnalyzed,
            !args.entities_produced.is_empty(),
        ),
        ("session_id", SessionAction::End, args.session_id.is_some()),
        // `completed` is the schema's default, so a client that fills defaults sends it on every action
        (
            "status",
            SessionAction::End,
            Some(args.status) != infer::END_STATUS.default,
        ),
    ];
    match given
        .into_iter()
        .find(|(_, owner, given)| *given && *owner != action)
    {
        Some((name, owner, _)) => {
            let message = format!(
                "'{name}' is an argument of action '{}', not of '{}'",
                infer::SESSION_ACTION.name_of(owner),
                infer::SESSION_ACTION.name_of(action)
            );
            Err(Box::new(
                McpError::new(ErrorCode::InvalidInput, message).with_argument(name),
            ))
        }
        None => Ok(()),
    }
}

/// The argument `value` holds, or the refusal that it is missing.
fn required<'a>(value: &'a Option<String>, name: &str) -> Result<&'a str, Box<McpError>> {
    value
        .as_deref()
        .ok_or_else(|| Box::new(crate::args::missing(name)))
}

/// What a recorded step replies.
fn reply(recorded: &Recorded) -> Reply {
    match recorded {
        Recorded::Started { session_id } => Reply {
            status: SessionStatus::Active.name().to_string(),
            session_id: Some(Data(session_id.to_string())),
            source_file: None,
            entities_produced: None,
        },
        Recorded::Marked {
            source_file,
            entities,
        } => Reply {
            status: "recorded".to_string(),
            session_id: None,
            source_file: Some(Data(source_file.to_string())),
            entities_produced: Some(entities.clone().into_iter().map(Data).collect()),
        },
        Recorded::Ended { session_id, status } => Reply {
            status: status.name().to_string(),
            session_id: Some(Data(session_id.to_string())),
            source_file: None,
            entities_produced: None,
        },
    }
}
