//! What a collector's run of its process capability is told and writes (D-36(1)): the files the host names from what the
//! collector declares, its report, its config file and its kept output. They fill `{report}` and `{config}`, so they
//! are part of what a person approves: the question shows them, the stored approval holds them, and the run reads them
//! from here. Each holds only what is plain to a shell and to a path, so none is code where a placeholder stands in a
//! script or in a config file.

use serde::{Deserialize, Serialize};
use specforge_protocol_types::{
    CollectorDescriptor, ExtensionDeclaration, PortScope, ProcessScope, REPORT_PLACEHOLDER, is_wild,
};

use crate::scope::word;

/// The files of one collector's run, each relative to the project root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectorRun {
    /// The collector's name.
    pub collector: String,
    /// The report the command writes, or a glob of the ones it names itself (ADR 0389).
    pub report: String,
    /// The config file the host writes before the run (ADR 0348 D2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<String>,
    /// Where the host keeps the command's standard output, when the collector captures it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<String>,
}

/// The only `capture` value: the command's standard output.
pub const CAPTURE_STDOUT: &str = "stdout";

impl CollectorRun {
    /// The files of `collector`, which runs `process` when its capability is a process one; none for a collector with no
    /// command that names no report, which reads through its ports (ADR 0345 D2).
    pub fn of(collector: &CollectorDescriptor, process: Option<&ProcessScope>) -> Option<Self> {
        let name = &collector.name;
        let own = |file: &str| format!(".specforge/reports/{name}.{file}");
        let report = match (&collector.report, &collector.capability) {
            (Some(report), _) => report.clone(),
            (None, Some(_)) => own("json"),
            (None, None) => return None,
        };
        let captures = collector.capture.as_deref() == Some(CAPTURE_STDOUT);
        let capture = captures.then(|| {
            // A report with no extension is a directory: the output is kept in it, else beside the file.
            if std::path::Path::new(&report).extension().is_none() {
                format!("{}/{name}.stdout.txt", report.trim_end_matches('/'))
            } else {
                format!("{report}.stdout.txt")
            }
        });
        Some(CollectorRun {
            collector: name.clone(),
            config: process
                .and_then(|process| process.config.as_ref())
                .map(|config| own(&config.name)),
            capture,
            report,
        })
    }

    /// Whether its report is a glob: one of its `/`-separated segments holds `*` or `?`.
    pub fn reports_a_glob(&self) -> bool {
        self.report.split('/').any(is_wild)
    }

    /// What a person approves of its report and its kept output, of `process`, each in one line.
    fn lines(&self, process: &ProcessScope) -> Vec<String> {
        const REPLACED: &str = "a file there is replaced";
        let at = word(&self.report);
        let report = if self.reports_a_glob() {
            format!("its report is read from {at}")
        } else if tells_its_report(process) {
            format!("reports to {at}, which it reads as {REPORT_PLACEHOLDER}; {REPLACED}")
        } else {
            format!("reports to {at}, which it reads as $SPECFORGE_REPORT; {REPLACED}")
        };
        let kept = (self.capture.iter())
            .map(|at| format!("its output is kept in {}; {REPLACED}", word(at)));
        std::iter::once(report).chain(kept).collect()
    }
}

/// Whether `process`'s command is told where its report goes, through `{report}` in its argv or its config: then it writes
/// the report itself, and `SPECFORGE_REPORT` is not set for it.
pub fn tells_its_report(process: &ProcessScope) -> bool {
    let config = process.config.iter().map(|config| &config.template);
    (process.argv.iter().chain(config)).any(|text| text.contains(REPORT_PLACEHOLDER))
}

/// What a person approves of the files `runs` name for `process`'s command, one line each; of several collectors, each
/// line opens with the one it is about.
pub fn run_lines(process: &ProcessScope, runs: &[CollectorRun]) -> Vec<String> {
    let several = runs.len() > 1;
    runs.iter()
        .flat_map(|run| {
            let about = |line| match several {
                true => format!("for {}: {line}", word(&run.collector)),
                false => line,
            };
            run.lines(process)
                .into_iter()
                .map(about)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Where `process`'s config file is written, by each of `runs`, as one text; its bare name when no collector runs it.
pub fn config_files(process: &ProcessScope, runs: &[CollectorRun]) -> Option<String> {
    let config = process.config.as_ref()?;
    let written: Vec<String> = (runs.iter())
        .filter_map(|run| run.config.as_deref())
        .map(word)
        .collect();
    Some(if written.is_empty() {
        word(&config.name)
    } else {
        written.join(" and ")
    })
}

/// The runs of the capability `name` on `port`: one for each collector of `declaration` that names it.
pub fn runs_of(
    declaration: &ExtensionDeclaration,
    name: &str,
    port: &PortScope,
) -> Vec<CollectorRun> {
    let PortScope::Process(process) = port else {
        return Vec::new();
    };
    (declaration.collectors.iter())
        .filter(|collector| collector.capability.as_deref() == Some(name))
        .filter_map(|collector| CollectorRun::of(collector, Some(process)))
        .collect()
}

/// Why `collector` is refused, by name: its name or its report holds a character a shell or a path reads as its own
/// (D-36(1)). A name is letters, digits and `._-`; a report those and `/`, and `*` and `?` for a glob, which no command
/// is told.
pub fn collector_refusal(collector: &CollectorDescriptor) -> Option<String> {
    let plain = |text: &str, more: &str| {
        !text.is_empty()
            && (text.chars())
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c) || more.contains(c))
    };
    if !plain(&collector.name, "") {
        return Some(
            "its name holds a character other than a letter, a digit, `.`, `_` or `-`, and it is in the path of a file \
             its command is given"
                .to_string(),
        );
    }
    let report = collector.report.as_deref()?;
    (!plain(report, "/*?")).then(|| {
        format!(
            "its report '{report}' holds a character other than a letter, a digit, `.`, `_`, `-` or `/` (`*` and `?` in \
             a glob), and a command is given that path"
        )
    })
}

#[cfg(test)]
mod tests;
