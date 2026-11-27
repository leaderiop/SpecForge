use crate::args::Arguments;
use crate::refusal::ArgumentOf;
use crate::reply::Answered;
use crate::target::ProjectRef;
use crate::target::{AnyProject, Project};
use crate::tool::{CoreTool, Effect, ReplySpec, ToolGroup};
use specforge_ops::analysis::analyze::{AnalyzeField, AnalyzeOptions, ReportSource, analyze};
use std::path::PathBuf;

/// `specforge.analyze`'s reply: the document `specforge analyze --format json`
/// prints (`McpAnalyzeResult`).
type Reply = specforge_ops::analysis::analyze::AnalyzeDocument;

/// `specforge.analyze`'s arguments.
#[derive(Debug, Arguments)]
pub struct Args {
    /// Analysis pass to run: all, contracts, or a pass an extension declares (`<extension>:<pass>`)
    #[arg(default = specforge_ops::analysis::analyze::EVERY_PASS.to_string())]
    pass: String,
    /// Promote warnings to errors
    strict: bool,
    /// Path to a specforge-report.json for the extension passes and the stray-record check
    test_results: Option<String>,
}

/// `specforge.analyze` — run the built-in analysis pass (contracts) plus
/// extension-owned compiler passes over the call's project and return
/// structured findings. Extension passes execute in the runtime the
/// project's environment was loaded in (ADR 0015, "The runtime travels with
/// the environment"): the served session's, or the session another project
/// was opened as for this call. With no project served and no `path`, there is nothing to
/// analyze: a no-project refusal.
pub(crate) struct Tool;

impl ArgumentOf<AnalyzeField> for Tool {
    fn argument(field: AnalyzeField) -> Option<&'static str> {
        match field {
            AnalyzeField::Pass => Some("pass"),
            AnalyzeField::Report => Some("test_results"),
        }
    }
}

impl CoreTool for Tool {
    const NAME: &'static str = "specforge.analyze";
    const DESCRIPTION: &'static str = "Run analysis passes (contracts: clause symmetry; extension passes as <extension>:<pass>) over the compiled project";
    const EFFECT: Effect = Effect::Reads {
        group: ToolGroup::Core,
    };
    const SPEC: ReplySpec = ReplySpec::Type("McpAnalyzeResult");
    const OPEN_VALUES: &'static [&'static str] = &["$.passes[].summary"];
    type Args = Args;
    type Input = Project<AnyProject>;
    type Returns = Answered<Reply>;

    fn call(project: ProjectRef<'_>, args: Args) -> Answered<Reply> {
        let view = project.view();
        // Without `test_results`, use what `specforge collect` last recorded at
        // the project root, as the CLI does.
        let options = AnalyzeOptions {
            pass: args.pass,
            strict: args.strict,
            report: match args.test_results {
                // A relative path names a file under the call's project, as the
                // paths of `specforge.format` do; one that resolves outside it, by `..`,
                // an absolute name or a symlink, is refused before it is read.
                Some(named) => ReportSource::Named {
                    path: PathBuf::from(named),
                    containment: project.caller().containment().clone(),
                },
                None => ReportSource::Recorded,
            },
            prove: None,
        };
        let outcome = analyze(&view, &options).map_err(Self::refused)?;
        Ok(outcome.document().into())
    }
}
