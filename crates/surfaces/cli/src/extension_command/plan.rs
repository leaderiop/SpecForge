//! What a writing command's plan became, as the command line prints it (ADR 0289): the command's own output first,
//! then the plan's diff (`--dry-run`) or the files written; a refused plan fails the command with the refusal.

use crate::pick::{FieldRows, Picked};
use crate::terminal::{Stream, Terminal, err, outln};
use serde_json::{Value, json};
use specforge_common::written_json::Json;
use specforge_ops::authoring::apply::{CommandRun, PlanOutcome};
use specforge_ops::extension::command::CommandFormat;
use specforge_ops::{OpError, Wrote};
use specforge_protocol_types::CommandError;
use std::collections::BTreeMap;
use std::path::Path;

/// Print `run` and return the exit code: the command's own when its plan was applied or previewed, 1 for a plan
/// the host refused. `root` names the files written. With `pick`, stdout holds only the values at its path of the
/// command's own answer, in its shape (never the `{output, plan, files_written}` document), and an answer that is not
/// JSON fails a command that passed.
pub(super) fn ended(
    run: CommandRun,
    format: CommandFormat,
    picked: &Picked<FieldRows>,
    root: &Path,
    terminal: &Terminal,
) -> i32 {
    // A state patch the host refused is reported beside what the run did, and the exit code is not 0.
    let state = run.state_refused.clone();
    let code = printed(run, format, picked, root, terminal);
    match state {
        Some(refusal) => {
            crate::extension_command::write_refusal(terminal, format, &refused(&refusal, format));
            code.max(1)
        }
        None => code,
    }
}

fn printed(
    run: CommandRun,
    format: CommandFormat,
    picked: &Picked<FieldRows>,
    root: &Path,
    terminal: &Terminal,
) -> i32 {
    let CommandRun { output, plan, .. } = run;
    let (edited, refusal) = match plan {
        Some(PlanOutcome::Applied(edited) | PlanOutcome::Previewed(edited)) => (Some(edited), None),
        Some(PlanOutcome::Refused(refusal)) => (None, Some(refusal)),
        Some(PlanOutcome::Failed) | None => (None, None),
    };
    if let Some(refusal) = refusal {
        if format == CommandFormat::Human {
            terminal.write_document(Stream::Out, &output.stdout);
        }
        crate::extension_command::write_refusal(terminal, format, &refused(&refusal, format));
        return 1;
    }
    // `--pick` reads the command's own answer, whether or not this run answered a plan
    if let Some(printed) = picked.printed(&output.stdout) {
        terminal.write_document(Stream::Err, &output.stderr);
        return match printed {
            Ok(lines) => {
                terminal.write_document(Stream::Out, &lines);
                output.exit_code
            }
            Err(refused) => {
                err!(terminal, "{refused}");
                if output.exit_code == 0 {
                    1
                } else {
                    output.exit_code
                }
            }
        };
    }
    let Some(edited) = edited else {
        crate::extension_command::write_output(terminal, format, &output.stdout);
        terminal.write_document(Stream::Err, &output.stderr);
        return output.exit_code;
    };
    match format {
        CommandFormat::Json => {
            // The command's answer as it wrote it, read as every answer is (D-33(2)): each number as written.
            let printed = Json::read(&output.stdout)
                .unwrap_or_else(|| Value::String(output.stdout.clone()).into());
            let mut document = BTreeMap::from([
                ("output", printed),
                ("plan", json!(edited.document()).into()),
            ]);
            if let Some(files) = edited.wrote.named(Some(root)) {
                document.insert("files_written", json!(files).into());
            }
            terminal.json(&document);
        }
        CommandFormat::Human => {
            terminal.write_document(Stream::Out, &output.stdout);
            let report = &edited.report;
            if !report.diff.is_empty() {
                terminal.write_document(Stream::Out, &format!("{}\n", report.diff.trim_end()));
            }
            match &edited.wrote {
                Wrote::Previewed => outln!(
                    terminal,
                    "dry run: {} file(s) would change; nothing was written",
                    report.affected_files.len()
                ),
                wrote => {
                    let files = wrote.named(Some(root)).unwrap_or_default();
                    if files.is_empty() {
                        outln!(terminal, "nothing to write");
                    } else {
                        let files: Vec<&str> = files.iter().map(|f| f.as_str()).collect();
                        outln!(terminal, "wrote: {}", files.join(", "));
                    }
                }
            }
        }
    }
    terminal.write_document(Stream::Err, &output.stderr);
    output.exit_code
}

/// A refused plan as stderr shows it: `error[code]: message` under `human`, the command's error object on one line
/// under `json`.
fn refused(refusal: &OpError, format: CommandFormat) -> String {
    match format {
        CommandFormat::Human => crate::shown::held(format_args!(
            "error[{}]: {}\n",
            refusal.code, refusal.message
        )),
        CommandFormat::Json => crate::shown::refusal_line(&CommandError {
            suggestion: refusal.suggestion.clone(),
            ..CommandError::new(refusal.code.to_string(), refusal.message.clone())
        }),
    }
}
