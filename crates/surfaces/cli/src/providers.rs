use crate::notes::Notes;
use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal};
use crate::terminal::{Terminal, outln};
use specforge_ops::extension;
use specforge_ops::view::ProjectView;

// `specforge providers`'s command line.
#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(flatten)]
    project: crate::project::ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl Args {
    /// `specforge providers`: the providers `specforge.json` configures, in
    /// declaration order, each with the status the scheme registry built from
    /// the loaded extensions gives it.
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let format = self.output.format;
        let project = match self.project.compile(ports) {
            Ok(project) => project,
            Err(error) => return Refusal::of(format).report(terminal, &error),
        };
        let listing = extension::providers(&ProjectView::of(&project));
        let (providers, diagnostics) = (&listing.providers, &listing.diagnostics.0);

        match format {
            OutputFormat::Json => {
                terminal.json(&listing);
            }
            OutputFormat::Human => {
                // The listing carries them: under human output each is a notice on stderr, escaped.
                Notes::new(terminal, format).carried(diagnostics);
                if providers.is_empty() {
                    outln!(terminal, "No providers configured.");
                    return Exit::Passed;
                }
                outln!(terminal, "Configured providers:");
                outln!(terminal);
                for provider in providers {
                    // Each is written in specforge.json, as the project chose it.
                    outln!(
                        terminal,
                        "  {} (extension: {})",
                        crate::shown::line(&provider.alias),
                        crate::shown::line(&provider.extension)
                    );
                    outln!(
                        terminal,
                        "    scheme: {} [{}]",
                        crate::shown::line(&provider.scheme),
                        provider.status.as_str()
                    );
                }
                outln!(terminal);
                outln!(terminal, "{} provider(s) configured.", providers.len());
            }
        }

        Exit::Passed
    }
}
