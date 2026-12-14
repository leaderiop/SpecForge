use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal, Written};
use crate::terminal::{Stream, Terminal, errln, outln};
use specforge_common::{Diagnostic, ProjectPath, ProjectRoot};
use specforge_formatter::unified_diff;
use specforge_ops::authoring::format::{self, Mode, Request};
use specforge_ops::{OpError, OpErrorKind};
use specforge_project::{RuntimeSource, SharedRuntime};
use std::path::{Path, PathBuf};
use std::sync::Arc;

// `specforge format`'s command line.
#[derive(clap::Args)]
pub(crate) struct Args {
    /// Explicit file or directory paths to format
    #[arg()]
    paths: Vec<PathBuf>,

    #[command(flatten)]
    project: crate::project::ProjectArg,

    /// Check formatting without modifying files (exit 1 if unformatted)
    #[arg(long)]
    check: bool,

    /// Show unified diff of formatting changes
    #[arg(long)]
    diff: bool,

    /// Read from stdin, write to stdout
    #[arg(long, conflicts_with_all = ["paths", "check", "diff"])]
    stdin: bool,

    #[command(flatten)]
    output: OutputArg,
}

impl Args {
    /// Run the `specforge format` command.
    ///
    /// Returns the exit, one rule in every mode (write, `--check`,
    /// `--diff`, `--stdin`) and output format:
    /// - 1 when a file could not be read or written, or has a region left
    ///   unformatted (W142); the other files, and the formatted parts, are
    ///   still written or printed;
    /// - 1 under `--check` when a file would change;
    /// - 0 otherwise.
    ///
    /// Under `--format json` it prints the format document `specforge.format`
    /// answers (ADR 0052) with the files it wrote, and nothing on stderr;
    /// `--stdin`, whose output is the formatted text, refuses it.
    pub(crate) fn run(self, terminal: &Terminal) -> Exit {
        let format = self.output.format;
        let runtime: SharedRuntime =
            Arc::new(specforge_component::ComponentRuntime::with_user_cache());
        let project_root = match self.project.root() {
            Ok(root) => root,
            Err(error) => return Refusal::of(format).report(terminal, &error),
        };
        if self.stdin {
            if format == OutputFormat::Json {
                return Refusal::of(format).report(
                    terminal,
                    &OpError::new(
                        OpErrorKind::InvalidInput,
                        OpErrorKind::InvalidInput.as_str(),
                        "--stdin prints the formatted text; it has no JSON form",
                    )
                    .with_suggestion("drop --format json, or name the files to format"),
                );
            }
            return run_stdin(&project_root, self.project.path(), runtime, terminal);
        }
        let mode = Mode::of_flags(self.check, self.diff, None);
        let outcome = match format::run(&Request {
            root: &project_root,
            paths: &self.paths,
            mode,
            caller: crate::caller::of(false, format, terminal),
            forms: format::Forms::loading(RuntimeSource::Fixed(Some(runtime.clone()))),
        }) {
            Ok(outcome) => outcome,
            // A config that does not say which files are the sources:
            // nothing was read or written.
            Err(error) => return Refusal::of(format).report(terminal, &error),
        };
        if format == OutputFormat::Json {
            terminal.json(&Written::of(
                outcome.document(self.diff),
                &outcome.wrote(),
                project_root.dir(),
            ));
            return Exit::of_verdict(outcome.ok());
        }
        if outcome.found_nothing() {
            errln!(terminal, "No .spec files found");
            return Exit::Passed;
        }
        for d in &outcome.diagnostics {
            print_diagnostic(d, terminal);
        }
        // A failed file is reported as every operation's failure is
        // (`error[CODE]: …`), its code and kind the OS-given ones.
        // The run's exit is its verdict (`outcome.ok()`), not this report's.
        // A file the user typed is shown as typed; one the run found, from the project root as
        // the document names it (ADR 0102 D4, ADR 0242). Either way on one line: a name is the project's, and may
        // hold ESC or a line feed.
        let shown = |path: &Path| {
            let name = match self.paths.is_empty() {
                true => ProjectPath::of(project_root.dir(), path).to_string(),
                false => path.display().to_string(),
            };
            crate::shown::line(&name).to_string()
        };
        for failure in &outcome.failures {
            let _ =
                Refusal::of(format).report(terminal, &failure.to_op_error(shown(failure.path())));
        }

        for change in &outcome.changes {
            let shown = shown(&change.path);
            if self.diff {
                // The file's own text: its lines kept, every other control character escaped.
                terminal.write_document(
                    Stream::Out,
                    &String::from(crate::shown::text(
                        &unified_diff(&shown, &change.before, &change.after).diff_text,
                    )),
                );
            } else if change.written || !mode.writes() {
                outln!(terminal, "{shown}");
            }
        }

        if mode == Mode::Write {
            errln!(
                terminal,
                "Formatted {} file(s), {} changed",
                outcome.checked,
                outcome.changes.len()
            );
        }

        Exit::of_verdict(outcome.ok())
    }
}

/// A diagnostic on stderr: `<file>: <message>` when it names a file, the
/// bare message when it is spanned in unnamed text (stdin), else
/// `<severity>[<code>]: <message>` (a configuration file's W141 or E069
/// names its file itself).
fn print_diagnostic(d: &Diagnostic, terminal: &Terminal) {
    let message = &d.message;
    match &d.span {
        Some(span) if !span.file.as_str().is_empty() => {
            errln!(
                terminal,
                "{}: {message}",
                crate::shown::line(span.file.as_str())
            );
        }
        Some(_) => errln!(terminal, "{message}"),
        None => errln!(terminal, "{}[{}]: {message}", d.severity, d.code),
    }
}

/// Format stdin, text of the project at `root` in `dir`, and write it to
/// stdout: it gets the configuration a file in `dir` would, and its values the forms
/// of the project at `root`. The formatted
/// text is printed even when a region was left unformatted; the exit code
/// is then 1.
fn run_stdin(root: &ProjectRoot, dir: &Path, runtime: SharedRuntime, terminal: &Terminal) -> Exit {
    let input = match terminal.read_to_string() {
        Ok(input) => input,
        Err(e) => {
            return Refusal::fixed().report(
                terminal,
                &OpError::new(
                    OpErrorKind::of_io(&e),
                    specforge_ops::FILE_UNREADABLE,
                    format!("failed to read stdin: {e}"),
                ),
            );
        }
    };

    let place = format::Place::InProject {
        root: root.dir(),
        dir,
    };
    let forms = format::Forms::loading(RuntimeSource::Fixed(Some(runtime)));
    let result = format::document(place, &input, None, None, &forms);

    for d in &result.diagnostics {
        print_diagnostic(d, terminal);
    }

    // The terminal masks every text it writes (D-25): written, a credential would come back as `****` and an editor
    // formatting through stdin would write that into the file.
    if specforge_common::credential_shape::holds_a_credential(&result.formatted) {
        return Refusal::fixed().report(
            terminal,
            &OpError::new(
                OpErrorKind::InvalidInput,
                OpErrorKind::InvalidInput.as_str(),
                "the formatted text holds a credential's shape, which the terminal writes as ****, so --stdin \
                 prints nothing rather than text that would replace it in the file",
            )
            .with_suggestion("format the file itself: specforge format <file>"),
        );
    }
    terminal.write_document(Stream::Out, &result.formatted);
    terminal.flush();

    Exit::of_verdict(result.complete())
}
