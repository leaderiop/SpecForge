//! `specforge://prompts/infer`: guidance for inferring spec entities from
//! code, by scope.

use serde::Serialize;
use specforge_common::DiagnosticList;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_ops::read::infer::{self, InferencePlanRequest, PlanDocument};
use specforge_ops::read::navigate::{AnchoredEntity, FileAnchorsField, FileMatch, anchors_of_file};

use crate::args::Arguments;
use crate::prompt::{CorePrompt, Prompted};
use crate::refusal::ArgumentOf;
use crate::tool::CoreTool;
use crate::tool::{ErrorCode, McpError};
use crate::tools::{analyze, edit, infer_progress, infer_session, query, schema, search, validate};
use specforge_ops::read::infer::KindGuideField;
use specforge_ops::view::ProjectView;
use specforge_registry::NotInferred;

/// The core tools the workflow protocol names, in the order it lists them.
const WORKFLOW_TOOLS: [&str; 7] = [
    infer_session::Tool::NAME,
    infer_progress::Tool::NAME,
    edit::Tool::NAME,
    validate::Tool::NAME,
    query::Tool::NAME,
    search::Tool::NAME,
    schema::Tool::NAME,
];

/// The infer prompt (`McpInferPromptResult`).
pub struct Prompt;

impl ArgumentOf<KindGuideField> for Prompt {
    fn argument(field: KindGuideField) -> Option<&'static str> {
        match field {
            KindGuideField::Kind => Some("scope"),
        }
    }
}

impl ArgumentOf<FileAnchorsField> for Prompt {
    fn argument(field: FileAnchorsField) -> Option<&'static str> {
        match field {
            FileAnchorsField::FilePath => Some("scope"),
        }
    }
}

impl CorePrompt for Prompt {
    const NAME: &'static str = "specforge://prompts/infer";
    const DESCRIPTION: &'static str =
        "Get inference guidance for discovering spec entities from code";
    const SPEC: &'static str = "McpInferPromptResult";
    const OPEN_VALUES: &'static [&'static str] = &["$.existing_entities"];
    type Args = Args;
    type Payload = Payload;

    fn render(view: ProjectView<'_>, args: Args) -> Result<Prompted<Payload>, Box<McpError>> {
        respond(&view, args)
    }
}

/// `specforge://prompts/infer`'s arguments.
#[derive(Debug, Arguments)]
pub struct Args {
    /// Scope: omit for the guides of the kinds an agent infers (or 'overview'), 'kind:{name}' for one kind's guide, 'file:{path}' for what a source file already has, 'plan' for the inference plan, 'workflow' for the step-by-step protocol
    scope: Option<String>,
    /// Directory under which the created entities' files go (scope "plan")
    target_spec_directory: Option<String>,
    /// Offset into the plan's unanalyzed/stale file lists for paging (scope "plan")
    #[arg(default = 0)]
    cursor: usize,
}

/// The scopes the prompt knows, as its refusal names them.
const SCOPES: &str = "omit it (or give overview) for the guides of the kinds an agent infers, or give kind:<name>, file:<path>, plan or workflow";

/// What the prompt is about: the `scope` argument read.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    /// No scope, or `overview`: the guides of the kinds an agent infers, and the names of the others.
    Overview,
    /// `kind:<name>`, the name as written (an undeclared kind is refused by `infer::kind_guide`).
    Kind(String),
    /// `file:<path>`.
    File(String),
    /// `plan`.
    Plan,
    /// `workflow`.
    Workflow,
}

impl Scope {
    /// The scope `scope` names. An empty kind, and a scope the prompt does not know, are invalid
    /// input on `scope` (ADR 0101 D2); an empty file is the source path reader's refusal (ADR 0253).
    fn parse(scope: Option<&str>) -> Result<Scope, Box<McpError>> {
        let invalid = |message: String| {
            Box::new(McpError::new(ErrorCode::InvalidInput, message).with_argument("scope"))
        };
        Ok(match scope {
            None | Some("") | Some("overview") => Scope::Overview,
            Some("plan") => Scope::Plan,
            Some("workflow") => Scope::Workflow,
            Some(s) if s.starts_with("kind:") => {
                let kind = s["kind:".len()..].to_string();
                if kind.is_empty() {
                    return Err(invalid("Empty kind name in scope 'kind:'".to_string()));
                }
                Scope::Kind(kind)
            }
            Some(s) if s.starts_with("file:") => Scope::File(s["file:".len()..].to_string()),
            Some(other) => return Err(invalid(format!("unknown scope '{other}': {SCOPES}"))),
        })
    }
}

/// The infer prompt's payload, one per scope, tagged by it
/// (`McpInferPromptResult`).
#[derive(Debug, Serialize, Shape)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum Payload {
    Overview(Overview),
    Kind(KindScope),
    File(FileScope),
    Plan(PlanDocument),
    Workflow(Workflow),
}

/// The project's guide, as `specforge infer-guide --format json` prints it,
/// then what the prompt adds.
#[derive(Debug, Serialize, Shape)]
pub struct Overview {
    #[serde(flatten)]
    pub guide: infer::GuideDocument,
    pub output_format: String,
    pub validation: String,
}

/// One kind's guide, then what the prompt adds.
#[derive(Debug, Serialize, Shape)]
pub struct KindScope {
    #[serde(flatten)]
    pub guide: infer::KindGuideDocument,
    pub validation: String,
}

/// What a source file already has, and the guides to infer the rest.
#[derive(Debug, Serialize, Shape)]
pub struct FileScope {
    pub file: Data<String>,
    pub match_mode: FileMatch,
    pub existing_entities_referencing_file: Vec<AnchoredEntity>,
    pub kinds: Vec<FileKind>,
    pub project_conventions: String,
    pub validation: String,
    /// What the anchors read noticed: I212 (nothing collected), W198 (a stale file); absent when nothing.
    #[serde(skip_serializing_if = "no_notices")]
    pub notices: DiagnosticList,
}

fn no_notices(notices: &DiagnosticList) -> bool {
    notices.0.is_empty()
}

/// One kind's guide in a file scope.
#[derive(Debug, Serialize, Shape)]
pub struct FileKind {
    pub kind: Data<String>,
    pub inference_guide: String,
}

/// The tools the workflow protocol names, and the kinds installed.
#[derive(Debug, Serialize, Shape)]
pub struct Workflow {
    pub tools: Vec<Data<&'static str>>,
    pub installed_kinds: Vec<Data<String>>,
}

/// The prompt over `project`.
fn respond(project: &ProjectView, args: Args) -> Outcome {
    match Scope::parse(args.scope.as_deref())? {
        Scope::Plan => get_plan(project, args.target_spec_directory.as_deref(), args.cursor),
        Scope::Workflow => Ok(get_workflow(project)),
        Scope::Kind(kind) => get_kind_scoped(project, &kind),
        Scope::File(file) => get_file_scoped(project, &file),
        Scope::Overview => Ok(get_overview(project)),
    }
}

/// A rendered prompt.
fn rendered(instruction: impl Into<String>, payload: Payload) -> Prompted<Payload> {
    Prompted {
        instruction: instruction.into(),
        payload,
    }
}

/// What the infer prompt answers: its instruction and its typed payload, or
/// the refusal.
type Outcome = Result<Prompted<Payload>, Box<McpError>>;

fn get_overview(project: &ProjectView) -> Prompted<Payload> {
    let guide = infer::guide(project);
    let payload = Payload::Overview(Overview {
        output_format: format!(
            "Create entities with {}, one `create` edit per entity (kind, id, title, a `file` under the {} directory, its fields and verify statements); it writes the `.spec` text. Entity IDs are names: words of letters, digits and underscores, joined by single '-' or '.' (snake_case by default, AUTH-01 and v1.0 allowed), 2-60 chars.",
            edit::Tool::NAME,
            guide.spec_directory
        ),
        validation: validation(),
        guide: guide.document(),
    });

    let instruction = format!(
        "You are inferring spec entities from this codebase. \
         Use the inference guides below to identify entities in the code, \
         create them with {}, and validate the project with {}. \
         Each kind has signals describing what to look for in code. \
         Do not duplicate entities that already exist. \
         The kinds under not_inferred are not inferred from a codebase: create none of their entities from code.",
        edit::Tool::NAME,
        validate::Tool::NAME
    );

    rendered(instruction, payload)
}

fn get_kind_scoped(project: &ProjectView, kind_name: &str) -> Outcome {
    let guide = infer::kind_guide(project, kind_name)
        .map_err(|refusal| Box::new(Prompt::refused(refusal)))?;
    let payload = Payload::Kind(KindScope {
        guide: guide.document(),
        validation: validation(),
    });

    let instruction = match guide.why_not_inferred() {
        Some(why) => format!(
            "Agents do not infer '{kind_name}' entities from a codebase: {why}. \
             The guide below describes the kind so its entities can be read; create none of them from code."
        ),
        None => format!(
            "You are inferring '{kind_name}' entities from this codebase. \
             Use the guide below. Do not duplicate the existing entity IDs listed."
        ),
    };

    Ok(rendered(instruction, payload))
}

/// What the agent runs after each edit, naming the tools as the tool table does.
fn validation() -> String {
    format!(
        "After each {} call, call {} to check for errors across files (and {} for coverage/contract findings). Fix any errors before proceeding.",
        edit::Tool::NAME,
        validate::Tool::NAME,
        analyze::Tool::NAME,
    )
}

fn get_file_scoped(project: &ProjectView, file_path: &str) -> Outcome {
    // The entities anchored to the file: the anchors read view's answer, the one
    // specforge.find_spec_for_source gives.
    let found = anchors_of_file(project, file_path)
        .map_err(|refusal| Box::new(<Prompt as ArgumentOf<FileAnchorsField>>::refused(refusal)))?
        .document();

    let guide = infer::guide(project);
    let kinds = guide
        .kinds
        .iter()
        .filter(|kind| kind.not_inferred.is_none())
        .map(|kind| FileKind {
            kind: Data(kind.keyword.to_string()),
            inference_guide: kind.guide.clone(),
        })
        .collect();

    let result = Payload::File(FileScope {
        file: Data(file_path.to_string()),
        match_mode: found.match_mode,
        existing_entities_referencing_file: found.entities,
        kinds,
        project_conventions: guide.conventions.unwrap_or("").to_string(),
        validation: validation(),
        notices: found.notices,
    });

    let instruction = format!(
        "You are inferring spec entities from the file '{}'. \
         The entities listed below already reference this file — do not duplicate them. \
         Use the kind guides to identify new entities.",
        file_path
    );

    Ok(rendered(instruction, result))
}

fn get_plan(project: &ProjectView, target_spec_directory: Option<&str>, cursor: usize) -> Outcome {
    let request = InferencePlanRequest {
        target_spec_directory,
        cursor,
    };
    let plan = infer::inference_plan(project, &request).map_err(McpError::from)?;
    let result = Payload::Plan(plan.document());

    // the files the item facts locate: none when no item fact does, the gaps' `item_facts == 0`
    if plan.progress.summary.files_total == 0 {
        let instruction = format!(
            "{}, then ask for the plan again. Until then, create entities with {} in files under '{}'.",
            infer::NO_ITEM_FACTS,
            edit::Tool::NAME,
            plan.target_spec_directory,
        );
        return Ok(rendered(instruction, result));
    }
    let instruction = format!(
        "Create a prioritized inference plan. There are {} unanalyzed files and {} stale files. \
         Create entities with {} in files under '{}'. Process files with the most entity signals first. \
         Use {} to track progress (start → mark_analyzed per file → end). \
         After each file, call {} to check for errors.",
        plan.unanalyzed.total,
        plan.stale.total,
        edit::Tool::NAME,
        plan.target_spec_directory,
        infer_session::Tool::NAME,
        validate::Tool::NAME,
    );

    Ok(rendered(instruction, result))
}

fn get_workflow(project: &ProjectView) -> Prompted<Payload> {
    let tool_names = WORKFLOW_TOOLS;

    let guide = infer::guide(project);
    // Every installed kind a spec file writes: a collector's facts never are (E115).
    let installed_kinds: Vec<String> = guide
        .kinds
        .iter()
        .filter(|kind| kind.not_inferred != Some(NotInferred::Collected))
        .map(|kind| kind.keyword.to_string())
        .collect();

    let [
        infer_session,
        infer_progress,
        edit,
        validate,
        query,
        search,
        _schema,
    ] = tool_names;
    // Step 2 names the kinds an agent infers from the codebase, as the guide marks them (ADR 0397 D8, D9): a record
    // of the work (`never_inferred`) and a person's kind (ADR 0289) are left out.
    let inferred_kinds: Vec<String> = guide
        .kinds
        .iter()
        .filter(|kind| kind.not_inferred.is_none())
        .map(|kind| format!("`{}`", kind.keyword))
        .collect();
    let identify = if inferred_kinds.is_empty() {
        "Identify entities: no installed kind is one an agent infers from the codebase; add an extension that \
         declares one to specforge.json, then ask for this workflow again"
            .to_string()
    } else {
        format!(
            "Identify entities of the installed kinds an agent infers from the codebase ({}) using their entity kind \
             guides",
            inferred_kinds.join(", ")
        )
    };
    let result = Payload::Workflow(Workflow {
        tools: tool_names.iter().copied().map(Data).collect(),
        installed_kinds: installed_kinds.into_iter().map(Data).collect(),
    });

    let workflow = format!(
        "\
## Inference Workflow Protocol

### Step 1: Start Session
Call `{infer_session}` with `action: \"start\"` and `agent: \"<your-id>\"`.
Optionally set `source_roots` to limit scanning scope.

### Step 2: Check Progress
Call `{infer_progress}` to see unanalyzed files and current project.

### Step 3: For Each Source File
1. Read the source file
2. {identify}
3. Create the discovered entities with `{edit}` (one `create` edit per entity; never write `.spec` text by hand)
4. Call `{validate}` to check for errors — fix any before proceeding
5. Call `{infer_session}` with `action: \"mark_analyzed\"`, `source_file`, and `entities_produced`

### Step 4: Validate Continuously
After every 3-5 files, call `{validate}` to catch cross-file issues.
Use `{search}` to find existing entities and avoid duplicates.
Use `{query}` to check how new entities connect to the graph.

### Step 5: End Session
Call `{infer_session}` with `action: \"end\"` and the `session_id` from Step 1.
Use `status: \"completed\"` when done, or `status: \"paused\"` to resume later.

### Retry Pattern
If validation fails, fix the entity with `{edit}` (set, link, unlink ...) and re-validate. Do not skip errors.
If a file has no identifiable entities, still mark it as analyzed with an empty `entities_produced`.
",
    );

    rendered(workflow, result)
}
