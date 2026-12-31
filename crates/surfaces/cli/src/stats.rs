use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal};
use crate::terminal::{Terminal, outln};
use specforge_ops::read::stats::Stats;
use specforge_ops::view::ProjectView;

// `specforge stats`'s command line.
#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(flatten)]
    project: crate::project::ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl Args {
    /// `specforge stats`: the stats operation over the project compiled at
    /// `path`.
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let format = self.output.format;
        let project = match self.project.compile(ports) {
            Ok(project) => project,
            Err(error) => return Refusal::measuring(self.output.format).report(terminal, &error),
        };
        let stats = specforge_ops::read::stats::stats(&ProjectView::of(&project));

        match format {
            OutputFormat::Json => terminal.json(&stats),
            OutputFormat::Human => print_human(&stats, terminal),
        }

        Exit::Passed
    }
}

fn print_human(stats: &Stats, terminal: &Terminal) {
    outln!(terminal, "Entities: {}", stats.entity_count);
    for row in &stats.entity_counts {
        outln!(terminal, "  {}: {}", row.kind, row.count);
    }
    outln!(terminal, "Edges:    {}", stats.edge_count);
    outln!(terminal, "Unconnected: {}", stats.unconnected_count);
    outln!(
        terminal,
        "Declared: {}% of {} testable",
        stats.declared_pct.round(),
        stats.testable_count
    );
    let found = stats.diagnostic_summary;
    if found.errors > 0 || found.warnings > 0 || found.infos > 0 {
        outln!(
            terminal,
            "Diagnostics: {} errors, {} warnings, {} info",
            found.errors,
            found.warnings,
            found.infos
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Facts;

    #[test]
    fn stats_writes_its_human_report_to_stdout() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("specforge.json"),
            r#"{"name":"t","version":"0.1.0","extensions":[]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("main.spec"),
            "behavior parse_input \"Parse\" {\n  contract \"x\"\n}\n",
        )
        .unwrap();
        let (terminal, capture) = Terminal::captured("", Facts::PIPED);

        let exit = Args {
            project: crate::project::ProjectArg::at(dir.path()),
            output: OutputArg {
                format: OutputFormat::Human,
            },
        }
        .run(&terminal, &crate::ports());

        assert_eq!(exit, Exit::Passed);
        assert!(
            capture.stdout().starts_with("Entities: 1\n  behavior: 1\n"),
            "{}",
            capture.stdout()
        );
        assert_eq!(capture.stderr(), "");
    }

    /// No surviving builtin declares a testable kind, so the share of
    /// testable entities that declare an obligation is rendered from a value.
    #[specforge_test_macros::test(requirement = "FEATURE-025")]
    fn the_human_report_says_the_declared_share_of_the_testable_entities() {
        let (terminal, capture) = Terminal::captured("", Facts::PIPED);
        let stats = Stats {
            entity_count: 3,
            entity_counts: Vec::new(),
            edge_count: 0,
            unconnected_count: 3,
            testable_count: 2,
            declared_count: 1,
            declared_pct: 50.0,
            diagnostic_summary: specforge_common::Counts::default(),
        };

        print_human(&stats, &terminal);

        assert!(
            capture.stdout().contains("\nDeclared: 50% of 2 testable\n"),
            "{}",
            capture.stdout()
        );
    }
}
