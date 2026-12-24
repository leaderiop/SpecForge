//! The capabilities an extension declares (ADR 0335 D2.1): the problems the declaration check reports (W021). A
//! capability with one grants nothing (`specforge_effects::sound_capabilities`).

use specforge_protocol_types::{
    ExtensionDeclaration, INSTALL_LINE_MAX, Owner, is_install_line, is_program_name,
};

/// The messages (W021), each with what to declare instead where one answer fits, about the capabilities `declaration`
/// makes, and about its collectors: a name and a report must be plain (D-36(1)), a `capability` a process one, a
/// collector that keeps a `capture` with no command has no output to keep (ADR 0345 D2), an install line must be one
/// printable line (ADR 0348 D4), and a `requires` program a bare program name (ADR 0389 D3).
pub(crate) fn problems(declaration: &ExtensionDeclaration) -> Vec<(String, Option<&'static str>)> {
    let name = declaration.name();
    let uncaptured = declaration
        .collectors
        .iter()
        .filter(|collector| collector.capture.is_some() && collector.capability.is_none())
        .map(move |collector| {
            format!(
                "extension '{name}': collector '{}' keeps a capture but declares no command, so there is no \
                 output to keep",
                collector.name
            )
        });
    let others: Vec<String> = uncaptured
        .chain(declaration.collectors.iter().filter_map(move |collector| {
            let line = collector.install.as_deref()?;
            (!is_install_line(line)).then(|| {
                format!(
                    "extension '{name}': collector '{}': its install line is empty, over {INSTALL_LINE_MAX} bytes \
                     or not printable",
                    collector.name
                )
            })
        }))
        .chain(declaration.collectors.iter().flat_map(move |collector| {
            collector
                .requires
                .iter()
                .filter(|program| !is_program_name(program))
                .map(move |program| {
                    format!(
                        "extension '{name}': collector '{}': its `requires` program '{}' is no bare program name \
                         (non-empty, no path separator, whitespace or control character)",
                        collector.name,
                        specforge_common::remedy::printable(program)
                    )
                })
        }))
        .collect();
    specforge_effects::capability_problems(declaration)
        .into_iter()
        .map(|problem| {
            let message = match problem.owner {
                Owner::Capability(index) => format!(
                    "extension '{name}': capability '{}' grants nothing: {}",
                    declaration.capabilities[index].name, problem.why
                ),
                Owner::Collector(index) => format!(
                    "extension '{name}': collector '{}' cannot run: {}",
                    declaration.collectors[index].name, problem.why
                ),
            };
            (message, problem.fix)
        })
        .chain(others.into_iter().map(|message| (message, None)))
        .collect()
}
