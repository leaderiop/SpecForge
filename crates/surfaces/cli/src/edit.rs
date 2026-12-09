//! `specforge set|unset|link|unlink|delete`: one typed edit of an entity each (ADR 0151); `specforge new` is in
//! `new.rs`. Each builds the `Edit` its words name and plans it over the compiled project; nothing is written when the
//! edited project would report an error it does not (E080). `--dry-run` prints the diff and writes nothing.

use crate::notes::Notes;
use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal, Written};
use crate::project::ProjectArg;
use crate::terminal::{Stream, Terminal, outln};
use specforge_ops::authoring::apply::Origin;
use specforge_ops::authoring::edit::{self, Edit, Input, Obligation, Revised};
use specforge_ops::view::ProjectView;
use specforge_ops::{OpError, OpErrorKind};
use specforge_project::CompiledProject;

/// The refusal of a command line that names no edit.
fn usage(message: &str) -> OpError {
    OpError::new(OpErrorKind::InvalidInput, "invalid_edit", message)
}

/// Plan `edits` over the project at `project`, write them unless `dry_run`, and print what they did.
pub(crate) fn execute(
    project: &ProjectArg,
    edits: Result<Vec<Edit>, OpError>,
    revision: Option<String>,
    dry_run: bool,
    format: OutputFormat,
    terminal: &Terminal,
    ports: &specforge_effects::Ports,
) -> Exit {
    let edits = match edits {
        Ok(edits) => edits,
        Err(error) => return Refusal::of(format).report(terminal, &error),
    };
    let compiled = match project.compile(ports) {
        Ok(compiled) => compiled,
        Err(error) => return Refusal::of(format).report(terminal, &error),
    };
    execute_on(&compiled, edits, revision, dry_run, format, terminal)
}

/// Plan `edits` over `compiled`, write them unless `dry_run`, and print what they did. It never compiles: the
/// caller's project is the one planned, validated and written.
pub(crate) fn execute_on(
    compiled: &CompiledProject,
    edits: Vec<Edit>,
    revision: Option<String>,
    dry_run: bool,
    format: OutputFormat,
    terminal: &Terminal,
) -> Exit {
    let view = ProjectView::of(compiled);
    let root = match view.project_root() {
        Ok(root) => root,
        Err(error) => return Refusal::of(format).report(terminal, &error),
    };
    let edits: Vec<Revised> = edits
        .into_iter()
        .map(|edit| Revised {
            edit,
            revision: revision.clone(),
        })
        .collect();
    let edited = match edit::run_revised(
        &view,
        &edits,
        dry_run,
        &Origin::cli(terminal.facts().interactive),
        crate::caller::of(false, format, terminal),
    ) {
        Ok(edited) => edited,
        Err(refusal) => return Refusal::of(format).at(root).report(terminal, &refusal),
    };
    let report = &edited.report;
    match format {
        OutputFormat::Json => {
            terminal.json(&Written::of(edited.document(), &edited.wrote, root));
        }
        OutputFormat::Human => {
            if !report.diff.is_empty() {
                terminal.write_document(Stream::Out, &format!("{}\n", report.diff.trim_end()));
            }
            let files = report.affected_files.len();
            match (edited.wrote.previewed(), files) {
                (_, 0) => outln!(terminal, "nothing to write"),
                (true, n) => outln!(
                    terminal,
                    "dry run: {n} file(s) would change; nothing was written"
                ),
                (false, n) => outln!(terminal, "wrote {n} file(s)"),
            }
            Notes::new(terminal, format).carried(&report.added.0);
        }
    }
    Exit::Passed
}

/// `specforge set <entity> <field> <value>…` / `specforge set <entity> --title <title>`.
#[derive(clap::Args)]
pub(crate) struct SetArgs {
    /// The entity to change
    entity: String,

    /// The field, or `field.entry` for one entry of a block field
    #[arg(conflicts_with = "title")]
    field: Option<String>,

    /// The value; a list field takes several (a reference list also one separated by commas)
    #[arg(num_args = 0.., conflicts_with = "title")]
    values: Vec<String>,

    /// Change the header title instead of a field
    #[arg(long, value_name = "TITLE")]
    title: Option<String>,

    /// An annotation to write after the value: `NAME` (`readonly`), or `NAME=VALUE`, written `@NAME "VALUE"`; replaces the field's
    #[arg(long = "annotation", value_name = "NAME[=VALUE]")]
    annotations: Vec<String>,

    /// Print the diff and write nothing
    #[arg(long)]
    dry_run: bool,

    /// The revision of the entity's file (`sha256:<digest>`, as `specforge.inspect` answers it): refused with
    /// `stale_revision` when the file has changed since
    #[arg(long, value_name = "REVISION")]
    revision: Option<String>,

    #[command(flatten)]
    project: ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl SetArgs {
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let format = self.output.format;
        let compiled = match self.project.compile(ports) {
            Ok(compiled) => compiled,
            Err(error) => return Refusal::of(format).report(terminal, &error),
        };
        let edits = self.edits(&ProjectView::of(&compiled));
        let edits = match edits {
            Ok(edits) => edits,
            Err(error) => return Refusal::of(format).report(terminal, &error),
        };
        execute_on(
            &compiled,
            edits,
            self.revision,
            self.dry_run,
            format,
            terminal,
        )
    }

    fn edits(&self, view: &ProjectView<'_>) -> Result<Vec<Edit>, OpError> {
        let entity_id = self.entity.clone();
        if let Some(title) = &self.title {
            return Ok(vec![Edit::Retitle {
                entity_id,
                title: title.clone(),
            }]);
        }
        let Some(field) = &self.field else {
            return Err(usage("set needs a field and a value, or --title"));
        };
        let value = match self.values.as_slice() {
            [] => return Err(usage("set needs a value (unset removes a field)")),
            // The declaration decides, never the text: a typed block or block list is JSON, any other field is text.
            [one] if edit::takes_json(view, &entity_id, field) => serde_json::from_str(one)
                .map_err(|e| {
                    usage(&format!(
                        "'{field}' takes JSON (an object, or an array of objects): {e}"
                    ))
                })?,
            [one] => Input::One(one.clone()),
            many => Input::Many(many.to_vec()),
        };
        Ok(vec![Edit::Set {
            entity_id,
            field: field.clone(),
            value,
            annotations: (!self.annotations.is_empty()).then(|| self.annotations.clone()),
        }])
    }
}

/// `specforge unset <entity> <field>`.
#[derive(clap::Args)]
pub(crate) struct UnsetArgs {
    /// The entity to change
    entity: String,

    /// The field to clear, or `field.entry` for one entry of a block field; over a file default it is written as none
    /// ([] or {})
    field: String,

    /// Print the diff and write nothing
    #[arg(long)]
    dry_run: bool,

    /// The revision of the entity's file (`sha256:<digest>`, as `specforge.inspect` answers it): refused with
    /// `stale_revision` when the file has changed since
    #[arg(long, value_name = "REVISION")]
    revision: Option<String>,

    #[command(flatten)]
    project: ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl UnsetArgs {
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let edits = Ok(vec![Edit::Unset {
            entity_id: self.entity,
            field: self.field,
        }]);
        execute(
            &self.project,
            edits,
            self.revision,
            self.dry_run,
            self.output.format,
            terminal,
            ports,
        )
    }
}

/// `specforge link|unlink <entity> <field> <target>` / `… <entity> --verify <kind:text>`.
#[derive(clap::Args)]
pub(crate) struct LinkArgs {
    /// The entity to change
    entity: String,

    /// The list field
    #[arg(requires = "target", conflicts_with = "verify")]
    field: Option<String>,

    /// The entity id (or text, for a string list) to add or remove
    #[arg(conflicts_with = "verify")]
    target: Option<String>,

    /// A `verify` obligation, on an entity of any kind: `kind:text` when `kind` is one of that kind's verify kinds,
    /// else the whole text; on a kind that accepts no verify, W158 reports the statements until they are removed
    #[arg(long, value_name = "KIND:TEXT", required_unless_present = "field")]
    verify: Option<String>,

    /// Print the diff and write nothing
    #[arg(long)]
    dry_run: bool,

    /// The revision of the entity's file (`sha256:<digest>`, as `specforge.inspect` answers it): refused with
    /// `stale_revision` when the file has changed since
    #[arg(long, value_name = "REVISION")]
    revision: Option<String>,

    #[command(flatten)]
    project: ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl LinkArgs {
    pub(crate) fn run(
        self,
        add: bool,
        terminal: &Terminal,
        ports: &specforge_effects::Ports,
    ) -> Exit {
        let entity_id = self.entity.clone();
        let edit = match (&self.verify, &self.field, &self.target) {
            (Some(verify), _, _) => {
                // The reading of the text needs the entity's kind, so the project is read first (ADR 0237).
                let compiled = match self.project.compile(ports) {
                    Ok(compiled) => compiled,
                    Err(error) => {
                        return Refusal::of(self.output.format).report(terminal, &error);
                    }
                };
                let Obligation { kind, text } =
                    Obligation::on(&ProjectView::of(&compiled), &entity_id, verify);
                let edit = if add {
                    Edit::AddVerify {
                        entity_id,
                        kind,
                        text,
                    }
                } else {
                    Edit::RemoveVerify {
                        entity_id,
                        kind,
                        text,
                    }
                };
                return execute_on(
                    &compiled,
                    vec![edit],
                    self.revision,
                    self.dry_run,
                    self.output.format,
                    terminal,
                );
            }
            (None, Some(field), Some(target)) if add => Edit::Link {
                entity_id,
                field: field.clone(),
                target: target.clone(),
            },
            (None, Some(field), Some(target)) => Edit::Unlink {
                entity_id,
                field: field.clone(),
                target: target.clone(),
            },
            _ => {
                return Refusal::of(self.output.format)
                    .report(terminal, &usage("name a field and a target, or --verify"));
            }
        };
        execute(
            &self.project,
            Ok(vec![edit]),
            self.revision,
            self.dry_run,
            self.output.format,
            terminal,
            ports,
        )
    }
}

/// `specforge delete <entity> [--unlink-references]`.
#[derive(clap::Args)]
pub(crate) struct DeleteArgs {
    /// The entity to delete
    entity: String,

    /// Remove every reference to it in the same change
    #[arg(long)]
    unlink_references: bool,

    /// Print the diff and write nothing
    #[arg(long)]
    dry_run: bool,

    /// The revision of the entity's file (`sha256:<digest>`, as `specforge.inspect` answers it): refused with
    /// `stale_revision` when the file has changed since
    #[arg(long, value_name = "REVISION")]
    revision: Option<String>,

    #[command(flatten)]
    project: ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl DeleteArgs {
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let edits = Ok(vec![Edit::Delete {
            entity_id: self.entity,
            unlink_references: self.unlink_references,
        }]);
        execute(
            &self.project,
            edits,
            self.revision,
            self.dry_run,
            self.output.format,
            terminal,
            ports,
        )
    }
}

#[cfg(test)]
mod human;

#[cfg(test)]
mod tests {
    use super::LinkArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Line {
        #[command(flatten)]
        args: LinkArgs,
    }

    fn parsed(words: &[&str]) -> Result<LinkArgs, clap::Error> {
        Line::try_parse_from(std::iter::once("link").chain(words.iter().copied())).map(|l| l.args)
    }

    #[specforge_test_macros::test(requirement = "FEATURE-131")]
    fn a_verify_text_excludes_a_field_and_a_target() {
        let verify = parsed(&["e", "--verify", "unit:works"]).expect("--verify alone parses");
        assert_eq!(verify.verify.as_deref(), Some("unit:works"));
        assert!(verify.field.is_none() && verify.target.is_none());
        for words in [
            &["e", "f", "t", "--verify", "x"][..],
            &["e", "f", "--verify", "x"],
            &["e", "f"],
            &["e"],
        ] {
            let refused = parsed(words)
                .err()
                .unwrap_or_else(|| panic!("{words:?} parsed"));
            assert_eq!(refused.exit_code(), 2, "{words:?}: {refused}");
        }
    }
}
