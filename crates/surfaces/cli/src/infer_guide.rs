use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal};
use crate::terminal::{Stream, Terminal, outln};
use specforge_common::remedy::Values;
use specforge_ops::read::infer::{InferenceGuide, KindGuide, guide, kind_guide};
use specforge_ops::view::ProjectView;

// `specforge infer-guide`'s command line.
#[derive(clap::Args)]
pub(crate) struct Args {
    /// Entity kind (omit for the guides of the kinds an agent infers, and the names of the others)
    kind: Option<String>,

    #[command(flatten)]
    project: crate::project::ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl Args {
    /// `specforge infer-guide [KIND]`: the inference guide read view over
    /// the project compiled at `path` (ADR 0015, "Prompt read views"):
    /// the guides of the kinds an agent infers and the names of the others
    /// with why (ADR 0397 D9), or one kind's guide. The JSON is the infer
    /// prompt's overview or kind-scope data without the prompt's own
    /// `output_format` and `validation` text. An undeclared kind is
    /// `unknown_kind` naming the closest declared kind (exit 1).
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let format = self.output.format;
        let project = match self.project.compile(ports) {
            Ok(project) => project,
            Err(error) => return Refusal::of(format).report(terminal, &error),
        };
        let view = ProjectView::of(&project);
        match self.kind.as_deref() {
            None => {
                let guide = guide(&view);
                match format {
                    OutputFormat::Json => terminal.json(&guide.document()),
                    OutputFormat::Human => print_overview(&guide, terminal),
                }
                Exit::Passed
            }
            Some(kind) => match kind_guide(&view, kind) {
                Ok(guide) => {
                    match format {
                        OutputFormat::Json => terminal.json(&guide.document()),
                        OutputFormat::Human => print_kind(&guide, terminal),
                    }
                    Exit::Passed
                }
                Err(error) => Refusal::of(format).report(terminal, &error),
            },
        }
    }
}

/// `text`, each non-empty line indented by `indent`.
fn indented(text: &str, indent: &str) -> String {
    text.lines()
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn print_overview(guide: &InferenceGuide, terminal: &Terminal) {
    for kind in guide
        .kinds
        .iter()
        .filter(|kind| kind.not_inferred.is_none())
    {
        match kind.description {
            Some(description) => outln!(
                terminal,
                "{} ({}): {description}",
                kind.keyword,
                kind.extension
            ),
            None => outln!(terminal, "{} ({})", kind.keyword, kind.extension),
        }
        let fields: Vec<String> = kind
            .fields
            .iter()
            .map(|field| {
                if field.declared().required {
                    format!("{}*", field.name())
                } else {
                    field.name().to_string()
                }
            })
            .collect();
        outln!(terminal, "  fields: {}", fields.join(", "));
        if !kind.guide.is_empty() {
            write_lines(&kind.guide, terminal);
        }
    }
    // One line per reason, in the order the reasons first come.
    let mut reasons: Vec<(&str, Vec<&str>)> = Vec::new();
    for kind in &guide.kinds {
        let Some(why) = kind.why_not_inferred() else {
            continue;
        };
        match reasons.iter_mut().find(|(reason, _)| *reason == why) {
            Some((_, kinds)) => kinds.push(kind.keyword),
            None => reasons.push((why, vec![kind.keyword])),
        }
    }
    for (why, kinds) in reasons {
        outln!(
            terminal,
            "Not inferred from a codebase ({why}): {}",
            kinds.join(", ")
        );
    }
    outln!(terminal);
    outln!(terminal, "Spec directory: {}", guide.spec_directory);
    if let Some(conventions) = guide.conventions {
        outln!(terminal, "Conventions: {conventions}");
    }
}

/// The lines of a guide or an example, indented: they hold the project's own guide and a declared value, so they go
/// through a door into a pipe too (D-35(6)).
fn write_lines(text: &str, terminal: &Terminal) {
    let text = format!("{}\n", indented(text, "  "));
    terminal.write_document(Stream::Out, &terminal.out_text(&text));
}

fn print_kind(guide: &KindGuide, terminal: &Terminal) {
    if let Some(why) = guide.why_not_inferred() {
        outln!(
            terminal,
            "Agents do not infer '{}' entities from a codebase: {why}.",
            guide.keyword
        );
    }
    match guide.description {
        Some(description) => outln!(
            terminal,
            "{} ({}): {description}",
            guide.keyword,
            guide.extension
        ),
        None => outln!(terminal, "{} ({})", guide.keyword, guide.extension),
    }
    outln!(terminal);
    outln!(terminal, "Fields:");
    for field in &guide.fields {
        let declared = field.declared();
        let absent = match declared.declared_default() {
            Some(default) => format!(" (absent: {})", crate::shown::line(default.exact())),
            None => String::new(),
        };
        outln!(
            terminal,
            "  {}  {}  {}  {}{absent}",
            field.name(),
            field.type_label(),
            if declared.required { "*" } else { "-" },
            declared.description.as_deref().unwrap_or("")
        );
    }
    if guide.existing.is_empty() {
        outln!(terminal, "Existing: none");
    } else {
        outln!(terminal, "Existing: {}", guide.existing.join(", "));
    }
    outln!(terminal, "Guide:");
    write_lines(&guide.guide, terminal);
    outln!(terminal, "Example:");
    write_lines(&guide.example(), terminal);
}
