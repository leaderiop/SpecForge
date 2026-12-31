//! `core.human_guard` (ADR 0301 Limits, K20c): the host's own deny-policy hook on a host's shell tool. A command line
//! that runs a human-attested command (`specforge <short> <command>`, `CommandDescriptor.human`) is refused, because
//! the check that stdin is a terminal passes where the agent's own shell is a pty (Cursor's terminal, Codex's pty
//! exec). The commands are read from the routed descriptors, not from a list, and the reason names the person's route.
//!
//! The line is matched as a whole, not at the executable's position: any word that is `specforge` (any case, a path,
//! `.exe`, even inside `$(…)`) followed anywhere by `<short> <command>` or `<short>:<command>` of a human route is
//! refused, so a wrapper with options, a shell keyword or a brace cannot hide it. A line that names specforge and cannot
//! be read is refused too. A false positive (`echo specforge t approve`) is the safe direction: the reason tells the
//! agent to ask the person.
//!
//! The texts a line hands on to be run are read the same way, for every shell the host knows (`crate::shells`):
//! - the word after `eval`;
//! - anywhere in the line after a shell, the word after any word that starts with one `-` and holds a `c`, whatever else
//!   it holds: zsh runs the text after `-c2` and `-c-`, and a reader of options that are letters would not see them;
//! - in the shell's own command, what the commit fact's reader takes for a script (`--command X`, `-C X`, the operand
//!   after the options). In another command of the line that is another program's: `sh x.sh && git -C ..`;
//! - after `su`, `runuser` or `fish` in their own command, the text glued to `-c` ([`GLUED`]). The other shells refuse
//!   such an option, so there it is a text of a script or of a program (`sh x.sh -m"docs: .."`).
//!
//! `git commit su -m"chore: .."` is read as su's `-mc` and refused where the text hides specforge.
//!
//! shortcut: a script file, a variable, `script(1)` typed by a person on the agent's behalf and a host with no shell
//! hook are not seen; they are the bound ADR 0301 names. Upgrade when a host can say who typed.

use specforge_protocol_types::{Decision, OnFailure, shell};

use super::Outcome;
use crate::host::{HookAnswer, HostHookEvent};
use crate::shells::{is_shell, program};
use crate::view::ProjectView;

pub use crate::host::render::HUMAN_GUARD;

/// The programs that run the text in the word of their `-c` (`su -lc'text'`), and the options that may stand before the
/// `c`: each takes no value and does not keep the text from running, as `-h`, `-V` and fish's `-n` do (util-linux's su(1)
/// and runuser(1), fish(1)).
const GLUED: [(&str, &str); 3] = [("su", "flmpPT"), ("runuser", "flmpPT"), ("fish", "ilNP")];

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

/// The words after the first of `words` that names such a program.
fn after(words: &[String], is: impl Fn(&str) -> bool) -> &[String] {
    let program = words.iter().position(|word| is(&named(word)));
    program.map_or(&[], |at| &words[at + 1..])
}

/// What stands before and after the first `c` of an option word: `l` and `text` of `-lc'text'`.
fn at_c(word: &str) -> Option<(&str, &str)> {
    let option = word.strip_prefix('-').filter(|o| !o.starts_with('-'))?;
    option.split_once('c')
}

/// The texts the commands of a line hand on to be run, each once and a line of its own (the module's doc).
fn handed_on(commands: &[Vec<String>], words: &[String]) -> Vec<String> {
    let next = |of: &[String], hands_on: fn(&str) -> bool| -> Vec<String> {
        (of.windows(2))
            .filter(|pair| hands_on(&pair[0]))
            .map(|pair| pair[1].clone())
            .collect()
    };
    let mut texts = next(words, |word| named(word) == "eval");
    texts.extend(next(after(words, is_shell), |word| at_c(word).is_some()));
    for command in commands {
        texts.extend(super::facts::scripts(after(command, is_shell)));
        for (program, options) in GLUED {
            let args = after(command, |name| name == program);
            texts.extend(
                (args.iter())
                    .filter_map(|word| at_c(word))
                    .filter(|(before, _)| before.chars().all(|o| options.contains(o)))
                    .map(|(_, text)| text.to_string()),
            );
        }
    }
    let mut seen = std::collections::HashSet::new();
    texts.retain(|text| seen.insert(text.clone()));
    texts
}

/// The human `specforge <short> <command>` that `line` runs, or that it hides from reading.
fn human_in(view: &ProjectView<'_>, line: &str, depth: u8) -> Option<Found> {
    let commands = match shell::commands(line) {
        Ok(commands) => commands,
        Err(_) if line.to_lowercase().contains("specforge") => return Some(Found::Unreadable),
        Err(_) => return None,
    };
    let words = commands.concat();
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
    handed_on(&commands, &words)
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
