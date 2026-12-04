//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! `secret_read_guard` (D-r44-8): a Read, a Grep or a shell command that reads `.env`, `.env.<suffix>` or `.secrets`
//! is refused, the templates (`.env.example`, `.sample`, `.template`, `.dist`) excepted. The shell command is read
//! from the tool's own `command` (upstream's tokenizer, ported), because the host's words lose where one command
//! ends and the next begins. Starting `gsd-debugger` as a CLI process is refused too.
//!
//! gsd-core modules this file ports: secrets.cjs. With #5627 (wrapper options, linear walk), #5046 (bundled short
//! flags) and #5513 (heredoc readings), and gsd-core v1.24.0's #5852 (sudo and doas values),
//! #6114 and #6433 (what find, xargs and watch run: `rereaders`), #6182 (what cat and tee print into a shell, and
//! the names fed to xargs: `feeds`), #5825 (the `@file` fields of gh and httpie: `feeds`), #6136 (a script nested
//! past three levels is denied: `rereaders`) and #5514 (the command an `env -S` string splits into: `env_split`), #5255 (a `$'…'` word read as bash,
//! zsh and dash read it: `ansi_c`; zsh's arithmetic, where a quote is not one: `zsh_math`), #5883 (a `\` in a word only a
//! regex can be is an escape, not a path separator: `names`) and #5884 (a search pattern, jq program or exclusion
//! value is a name: `git`).

mod ansi_c;
mod command;
mod debugger;
mod env_split;
mod feeds;
mod git;
mod git_config;
mod grammar;
mod group;
mod heredoc;
mod inline;
mod names;
mod param_reader;
mod params;
mod printf;
mod programs;
mod rereaders;
mod runners;
mod scan;
mod shell;
mod spans;
mod startup;
#[cfg(test)]
mod tests;
mod wrappers;
mod written;
mod zsh_math;

use specforge_extension_sdk::prelude::*;

use super::facts::Facts;
use rereaders::{MAX_NESTING_DEPTH, Unread};

const MAX_COMMAND_LENGTH: usize = 1024 * 1024;
const PATTERN: &str = ".env, .env.<suffix> (except .env.example/.sample/.template/.dist), .secrets";

fn deny(code: &str, tool: &str, target: &str) -> HookOutput {
    HookOutput::deny(match code {
        "command-too-large" => format!(
            "Secret read guard (gsd.secret_read_guard): this Bash command is over {MAX_COMMAND_LENGTH} characters and \
             cannot be checked for secret-file reads. Split it into smaller commands."
        ),
        // one code for every nesting limit, where upstream has `nesting-too-deep` and `split-string-too-deep`
        // (`[nesting-code]`): `target` names the limit passed
        "command-too-nested" if target == "scripts" => format!(
            "Secret read guard (gsd.secret_read_guard): this Bash command runs a script or a command nested past \
             {MAX_NESTING_DEPTH} scripts (a shell's -c, eval, a substitution, a command xargs, find or watch starts) \
             and is denied rather than read, because the innermost one cannot be checked for secret-file reads. \
             Flatten it or split it into smaller commands."
        ),
        "command-too-nested" if target == "splits" => format!(
            "Secret read guard (gsd.secret_read_guard): this Bash command nests env -S strings past \
             {MAX_NESTING_DEPTH} levels and is denied rather than read, because the command they run cannot be \
             checked for secret-file reads. Run that command without the nested env -S strings."
        ),
        "command-too-nested" => format!(
            "Secret read guard (gsd.secret_read_guard): this Bash command nests command substitutions or heredocs \
             deeper than {} levels and is denied rather than read, because what it runs cannot be checked for \
             secret-file reads. Split it into smaller commands.",
            shell::MAX_SPAN_DEPTH
        ),
        // upstream reports the word as a read (`[expansion-too-complex]`): it names no file, so the denial says why
        "command-too-complex" if target == "variants" => format!(
            "Secret read guard (gsd.secret_read_guard): this Bash command holds a word whose ${{name:-word}} \
             defaults expand to more than {} variants, or nest past {} levels, and is denied rather than read, \
             because the names it can expand to cannot all be checked for secret-file reads. Spell the word \
             without the defaults, or split the command.",
            params::MAX_PARAM_VARIANTS,
            params::MAX_PARAM_LEVELS
        ),
        "command-too-complex" if target == "arithmetic" => format!(
            "Secret read guard (gsd.secret_read_guard): this Bash command holds zsh arithmetic openers ($[, $(( or \
             (( beside a quote), or ${{…}} expansions, $( ) spans and quotes inside one another, that take more than \
             {} characters to read and is denied rather than read, because what it runs cannot be checked for \
             secret-file reads. Close each opener, or split the command.",
            zsh_math::MAX_MATH_STEPS
        ),
        "command-too-complex" => format!(
            "Secret read guard (gsd.secret_read_guard): this Bash command takes more than {} tokens to read \
             across its nested scripts and heredoc bodies and is denied rather than read, because what it runs \
             cannot be checked for secret-file reads. Split it into smaller commands.",
            shell::MAX_SCAN_TOKENS
        ),
        // upstream's `ansi-c-unterminated` and `ansi-c-undecodable` (#5255)
        "ansi-c-unterminated" => "Secret read guard (gsd.secret_read_guard): this Bash command holds an unterminated \
             $'…' word: its quote never closes, so the rest of the command cannot be checked for secret-file reads. \
             Close the quote, or use plain quotes."
            .into(),
        "ansi-c-undecodable" => "Secret read guard (gsd.secret_read_guard): this Bash command holds a $'…' escape no \
             shell decodes to one value (a NUL, which shells cut differently, or a code point zsh refuses), so the \
             word cannot be checked for a secret-file name. Spell the word with plain quotes, or let the command \
             decode the bytes itself (printf '\\xNN')."
            .into(),
        // upstream counts such a list as a launch (`[expansion-too-complex]`)
        "brace-list-too-complex" => format!(
            "Secret read guard (gsd.secret_read_guard): this Bash command holds a word whose brace list expands to \
             more than {} words, or past 256 letter ranges or {} bytes of words across the command, and is denied \
             rather than read, because the names it expands to (a file a command reads, the agent claude starts) \
             cannot all be checked. Spell the word without the brace list.",
            names::MAX_GLOB_ALTERNATIVES,
            names::MAX_EXPANDED_BYTES
        ),
        // upstream reads no program (`[program-operands]`) and no command setting (`[command-settings]`)
        "program-too-complex" => "Secret read guard (gsd.secret_read_guard): this Bash command runs a program \
             that runs a command or reads a file whose text or name it computes as it runs (sed's e command with \
             no command, or the s///e flag, which run the text sed reads; an awk getline <, pipe, system() or \
             ARGV assignment given a variable or a concatenation; a gawk extension; a git --config-env command \
             setting whose variable the command does not set), and is denied rather than \
             read, because that command or file cannot be checked for secret-file reads. Spell the command or the \
             file name as one literal string in the program."
            .into(),
        // upstream reads no script the agent runs (`[same-line-scripts]`)
        "script-unreadable" => "Secret read guard (gsd.secret_read_guard): this Bash command writes a file whose text \
             the guard cannot read (another command's output, a stderr redirect, a download, a copy of a file on disk, \
             a program or a tool that names the file) and then runs it (sh FILE, ./FILE, source or ., BASH_ENV or ENV, \
             a zsh or shell startup file, an interpreter's script), and is denied rather than read, because the \
             script it runs cannot be checked for secret-file reads. Write the script with echo, printf, cat or tee \
             from text in the command, or run its commands directly."
            .into(),
        "glob-too-complex" => format!(
            "Secret read guard (gsd.secret_read_guard): the Grep glob '{target}' expands to more than 64 \
             alternatives and cannot be checked for secret-file matches. Use a narrower glob."
        ),
        "debugger-cli-spawn" => format!(
            "Debugger spawn guard (gsd.secret_read_guard): this Bash command launches the debugger as a CLI process \
             ('--agent {target}'). A shell-spawned debugger runs detached, returns no structured result, and the \
             debug checkpoint never advances. Spawn it with the Agent tool instead: \
             Agent(subagent_type=\"gsd-debugger\", run_in_background=false, ...) and wait for its structured return."
        ),
        _ => format!(
            "Secret read guard (gsd.secret_read_guard): {tool} would read '{target}', which matches a protected \
             secret-file pattern ({PATTERN}). Secret values must not be read into the conversation. If you need a \
             specific value, ask the user for it; if you need the variable NAMES, read the non-secret template \
             (.env.example) instead."
        ),
    })
}

/// The command a shell tool runs: a string, or Codex's argv (`["bash", "-lc", script]`) as the line that runs exactly
/// those words.
fn command_of(f: &Facts) -> String {
    match f.input.get("command") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Array(a)) if f.host == "codex" => {
            argv_line(a.iter().filter_map(|w| w.as_str()))
        }
        _ => String::new(),
    }
}

/// An argv as a shell line: each word single-quoted (a `'` as `'\''`), so the tokenizer reads back exactly the words,
/// whatever they hold. An argv is no shell text: only the script a shell among them is handed (`bash -lc …`) is read
/// as a script, by the scan's own re-readers.
fn argv_line<'w>(words: impl Iterator<Item = &'w str>) -> String {
    words
        .map(|w| format!("'{}'", w.replace('\'', r"'\''")))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn secret_read_guard(f: &Facts) -> HookOutput {
    let tool = f.tool.as_str();
    match f.class.as_str() {
        "read" => {
            let path = f.input_str("file_path").unwrap_or_default();
            if names::names_secret(path) {
                return deny("secret-read", tool, path);
            }
        }
        "search" => {
            let path = f
                .input_str("path")
                .or_else(|| f.input_str("file_path"))
                .unwrap_or_default();
            if names::names_secret(path) {
                return deny("secret-read", tool, path);
            }
            let glob = f.input_str("glob").unwrap_or_default();
            if !glob.is_empty()
                && let Some(code) = names::classify_glob(glob)
            {
                return deny(code, tool, glob);
            }
        }
        "shell" => {
            let command = command_of(f);
            if command.is_empty() {
                return HookOutput::default();
            }
            if command.len() > MAX_COMMAND_LENGTH {
                return deny("command-too-large", tool, "");
            }
            // each scan reads the line once per reading of an `env -S` string it holds (`env_split`)
            // under each reading the secret scan, then the debugger-spawn check: the first read or launch any reading
            // finds is the denial, as upstream's `scanBashReadings` ranks them (#5514)
            let ((found, stop), deep) = rereaders::held(|| {
                shell::judged(|| {
                    env_split::each_reading(|| {
                        scan::find_secret_read(&command, 0)
                            .or_else(|| scan::find_secret_read_under_other_readings(&command))
                            .map(|hit| ("secret-read", hit))
                            // a stopped scan is denied as such, and a `$'…'` word with no value is the secret scan's
                            // block: the spawn check, which counts no tokens, does not run after either
                            .or_else(|| {
                                if shell::stopped() || rereaders::holds_unreadable_span() {
                                    return None;
                                }
                                shell::untallied(|| {
                                    debugger::find_debugger_spawn_either_way(&command)
                                })
                                .map(|spawn| ("debugger-cli-spawn", spawn))
                            })
                    })
                })
            });
            // Judged before the read: a stopped scan did not read the rest, so no hit is no evidence.
            match stop {
                Some(shell::Stop::Nested) => return deny("command-too-nested", tool, "spans"),
                Some(shell::Stop::Complex) => return deny("command-too-complex", tool, ""),
                Some(shell::Stop::Variants) => {
                    return deny("command-too-complex", tool, "variants");
                }
                Some(shell::Stop::Arithmetic) => {
                    return deny("command-too-complex", tool, "arithmetic");
                }
                None => {}
            }
            if let Some((code, target)) = found {
                return deny(code, tool, &target);
            }
            // what a scan could not read (past a nesting limit, a `$'…'` word with no value) denies unless a read or a
            // spawn found elsewhere is the denial
            match deep {
                Some(Unread::Scripts) => return deny("command-too-nested", tool, "scripts"),
                Some(Unread::Splits) => return deny("command-too-nested", tool, "splits"),
                Some(Unread::Unterminated) => return deny("ansi-c-unterminated", tool, ""),
                Some(Unread::Undecodable) => return deny("ansi-c-undecodable", tool, ""),
                Some(Unread::Braces) => return deny("brace-list-too-complex", tool, ""),
                Some(Unread::Program) => return deny("program-too-complex", tool, ""),
                Some(Unread::Written) => return deny("script-unreadable", tool, ""),
                None => {}
            }
        }
        _ => {}
    }
    HookOutput::default()
}

pub(super) fn declare(c: &mut ContributionsBuilder) {
    c.hook("secret_read_guard", HookEvent::PreTool, |h| {
        h.description("Refuses a read of .env, .env.<suffix> or .secrets by a Read, a Grep or a shell command")
            .tools(&["read", "search", "shell"])
            // a guard that cannot judge a command refuses it; upstream fails open (#3911)
            .on_failure_deny()
            .handler(|call| Ok(secret_read_guard(&Facts::of(call))));
    });
}
