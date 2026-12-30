//! `core.human_guard` (ADR 0301 Limits, K20c): the host's own deny-policy hook on a host's shell tool. A command line
//! that runs a human-attested command (`specforge <short> <command>`, `CommandDescriptor.human`) is refused, because
//! the check that stdin is a terminal passes where the agent's own shell is a pty (Cursor's terminal, Codex's pty
//! exec). The commands are read from the routed descriptors, not from a list, and the reason names the person's route.
//!
//! The line is matched as a whole, not at the executable's position: any word that is `specforge` (any case, a path,
//! `.exe`, even inside `$(…)`) followed anywhere by `<short> <command>` or `<short>:<command>` of a human route is
//! refused, so a wrapper with options, a shell keyword or a brace cannot hide it. The script a shell is handed (any the
//! host knows: `crate::shells`) and the argument of `eval` are read the same way. A line that names specforge and cannot
//! be read is refused too. A false positive (`echo specforge t approve`) is the safe direction: the reason tells the
//! agent to ask the person.
//!
//! shortcut: a script file, a variable, `script(1)` typed by a person on the agent's behalf and a host with no shell
//! hook are not seen; they are the bound ADR 0301 names. Upgrade when a host can say who typed.

use specforge_protocol_types::{Decision, OnFailure, shell};

use super::Outcome;
use crate::host::{HookAnswer, HostHookEvent};
use crate::shells::{is_shell, program};
use crate::view::ProjectView;

pub use crate::host::render::HUMAN_GUARD;

/// What the guard found in a line.
enum Found {
    Command(String),
    Unreadable,
}

/// The [`program`] `word` names, read looser than a command's: past a `\`, without `.exe` and without the quoting or
/// substitution characters glued to it (`specforge)`, `` specforge` ``).
fn named(word: &str) -> String {
    let name = program(word);
    let name = name.rsplit('\\').next().unwrap_or_default();
    let name = name.trim_matches(|c: char| !c.is_alphanumeric());
    name.strip_suffix(".exe").unwrap_or(name).to_string()
}

/// The texts `words` hand on to be run, each a line of its own: `eval`'s, and what the shells among them may take for a
/// script, one glued to its option (`su -c'text'`) too.
fn handed_on(words: &[String]) -> Vec<String> {
    let evaluated = (words.windows(2))
        .filter(|pair| named(&pair[0]) == "eval")
        .map(|pair| pair[1].clone());
    let shell = words.iter().position(|word| is_shell(&named(word)));
    let args = shell.map_or(&[][..], |at| &words[at + 1..]);
    let glued = (args.iter())
        .filter(|word| !word.starts_with("--"))
        .filter_map(|word| Some(word.strip_prefix('-')?.split_once('c')?.1.to_string()));
    evaluated
        .chain(super::facts::scripts(args))
        .chain(glued)
        .collect()
}

/// The human `specforge <short> <command>` that `line` runs, or that it hides from reading.
fn human_in(view: &ProjectView<'_>, line: &str, depth: u8) -> Option<Found> {
    let words = match shell::words(line) {
        Ok(words) => words,
        Err(_) if line.to_lowercase().contains("specforge") => return Some(Found::Unreadable),
        Err(_) => return None,
    };
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let routes = view.registries().commands().routed();
    for (i, word) in words.iter().enumerate() {
        if named(word) == "specforge" {
            let hit = routes.iter().filter(|r| r.declaration().human).find(|r| {
                let (short, cli) = (r.short().to_lowercase(), r.cli_name().to_lowercase());
                let joined = format!("{short}:{cli}");
                (i + 1..lower.len()).any(|j| {
                    lower[j] == joined || (lower[j] == short && lower.get(j + 1) == Some(&cli))
                })
            });
            if let Some(r) = hit {
                return Some(Found::Command(format!(
                    "specforge {} {}",
                    r.short(),
                    r.cli_name()
                )));
            }
        }
    }
    if depth == 3 {
        return None;
    }
    let texts = handed_on(&words);
    texts
        .iter()
        .find_map(|text| human_in(view, text, depth + 1))
}

/// Its answer to `event`. A project that cannot say what it declares (`unsaid`: why) cannot say which commands are a
/// person's, so every shell call is denied (D-35(3)).
pub(super) fn run(view: &ProjectView<'_>, event: &HostHookEvent, unsaid: Option<&str>) -> Outcome {
    let Some(line) = event
        .tool
        .as_ref()
        .filter(|t| t.class == "shell")
        .and_then(|t| t.input.get("command")?.as_str())
    else {
        return Outcome::default();
    };
    let Some(found) = human_in(view, line, 0) else {
        return match unsaid {
            Some(why) => {
                let root = view.env().root();
                super::unsaid::held(root, HUMAN_GUARD, OnFailure::Deny, event, why)
            }
            None => Outcome::default(),
        };
    };
    let reason = match found {
        Found::Command(found) => format!(
            "`{found}` records what a person says, so it runs only for a person at their own terminal \
             (ADR 0301). Ask the person to run it themselves; do not run it from a shell tool."
        ),
        Found::Unreadable => "this command line names specforge and cannot be read, so the human-attested commands \
             it might run cannot be ruled out (ADR 0301). Write it plainly, or ask the person to run it."
            .to_string(),
    };
    Outcome {
        answer: HookAnswer {
            decision: Some(Decision::Deny),
            // It quotes the command line the tool was given: through the display door.
            reason: Some(specforge_common::remedy::printable_lines(&reason).into()),
            ..HookAnswer::default()
        },
        ..Outcome::default()
    }
}
