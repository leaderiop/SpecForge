//! One test per text re-port of gsd-core v1.24.0's adoption map, each named after what fails when the embedded text is
//! wrong. Each reads the text an agent reads: the asset as embedded, or the prompt as it renders on every host.

use gsd_core::prompts::render_text;
use prompt_combos::prompts;

#[path = "common/prompt_combos.rs"]
mod prompt_combos;

const HOSTS: [&str; 3] = ["claude-code", "codex", "cursor"];

/// The text of the prompt `command` (its stem, `new-project`) on every host, rendered with no argument.
fn rendered(command: &str) -> Vec<(&'static str, String)> {
    let (_, combos) = prompts()
        .into_iter()
        .find(|(stem, _)| stem == command)
        .unwrap_or_else(|| panic!("{command} is not a prompt"));
    let (arguments, values) = &combos[0];
    HOSTS
        .iter()
        .map(|host| {
            let text = render_text(command, host, arguments, values)
                .unwrap_or_else(|e| panic!("{command} on {host}: {e}"));
            (*host, text)
        })
        .collect()
}

/// v1.20.1 #104 / v1.21 #35 (upstream #5905): a new project or milestone is discussed before it is planned, so the
/// command's hand-off names `discuss-phase` as the next step, and `plan-phase` never "starts execution".
#[test]
fn the_new_project_and_milestone_hand_off_to_discuss_phase() {
    for command in ["new-project", "new-milestone"] {
        for (host, text) in rendered(command) {
            let after = text
                .lines()
                .find(|l| l.starts_with("**After"))
                .unwrap_or_else(|| panic!("{command} on {host}: no `**After` hand-off line"));
            assert!(
                after.contains("gsd-discuss-phase") && after.contains("gsd-execute-phase"),
                "{command} on {host}: the hand-off does not name discuss-phase, then execute-phase: {after}"
            );
            assert!(
                !text.contains("to start execution"),
                "{command} on {host}: says plan-phase starts execution: {after}"
            );
        }
    }
}
