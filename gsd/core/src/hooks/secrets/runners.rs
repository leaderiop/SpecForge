//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the "wrapper the table does not list" gap its header documents), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The commands that run a shell script, a shell's input or a command of their own whose grammar is no wrapper's
//! (`wrappers`): `script` under util-linux's and BSD's options, `runuser -u USER cmd`, `sg GROUP cmd`, `newgrp`, `at`
//! and `batch`, and the tools that take shell strings (`tmux`, `screen`, `hyperfine`, `parallel`, `entr`,
//! `watchexec`). Upstream reads none of them; `script -q /dev/null sh -c 'cat .env'` and `newgrp staff <<< 'cat .env'`
//! printed a fake `.env` on macOS, and `tmux new-session -d 'cat .env > o'` wrote it where `cat o` read it.

use super::command::listed;
use super::rereaders::Rerun;
use super::shell::Token;

/// The runners whose every operand may be a shell string they run, or the keys they type into a shell: each is read
/// as a script, and the words from the first that is no option on as the command they start.
const SHELL_STRINGS: [&str; 6] = [
    "tmux",
    "screen",
    "hyperfine",
    "parallel",
    "entr",
    "watchexec",
];

/// What `base` with operands `ops` runs, when it is one of these commands.
pub(super) fn reruns<'a>(base: &str, ops: &[&'a Token]) -> Vec<Rerun<'a>> {
    match base.as_bytes() {
        b"script" => script(ops),
        b"runuser" => user_command(ops).into_iter().collect(),
        b"sg" => sg(ops).into_iter().collect(),
        // a shell (newgrp's) or a job (at's, batch's) read from the input
        b"newgrp" | b"at" | b"batch" => vec![Rerun::ShellInput(Vec::new())],
        // screen's options that take a value word (`-S name`), so the command after them is found
        b"screen" => shell_strings(ops, "cehpSsTt"),
        _ if listed(&SHELL_STRINGS, base) => shell_strings(ops, ""),
        _ => Vec::new(),
    }
}

/// `script` read both ways, so neither grammar hides what it runs. util-linux: `-c CMD` (or `--command`, anywhere among
/// the operands, as getopt_long permutes them) runs `$SHELL -c CMD`, and with none an interactive shell reads the
/// input; `-t[FILE]` takes only an attached value. BSD and macOS: options up to the first operand (`-t TIME`, `-T FMT`
/// take a value), then the log file, then the command's words, and with none a shell reads the input.
fn script<'a>(ops: &[&'a Token]) -> Vec<Rerun<'a>> {
    const GNU_VALUED: &str = "cEBIOTmo";
    const GNU_LONG: [&str; 8] = [
        "--command",
        "--echo",
        "--log-io",
        "--log-in",
        "--log-out",
        "--log-timing",
        "--logging-format",
        "--output-limit",
    ];
    let mut runs = Vec::new();
    let mut k = 0;
    while let Some(word) = ops.get(k) {
        let t = word.text.as_str();
        k += 1;
        if t == "--" {
            break;
        }
        if let Some(long) = t.strip_prefix("--") {
            let (name, attached) = long
                .split_once('=')
                .map_or((long, None), |(n, v)| (n, Some(v)));
            let Some(option) = GNU_LONG
                .iter()
                .find(|o| !name.is_empty() && o[2..].starts_with(name))
            else {
                continue;
            };
            let value = attached.map(str::to_string).or_else(|| {
                k += 1;
                ops.get(k - 1).map(|v| v.text.to_string())
            });
            if *option == "--command" {
                runs.extend(value.map(Rerun::Script));
            }
            continue;
        }
        if t.len() < 2 || !t.starts_with('-') {
            continue;
        }
        for (i, c) in t.char_indices().skip(1) {
            let rest = &t[i + c.len_utf8()..];
            if c == 't' {
                break;
            }
            if GNU_VALUED.contains(c) {
                let value = if rest.is_empty() {
                    k += 1;
                    ops.get(k - 1).map(|v| v.text.to_string())
                } else {
                    Some(rest.to_string())
                };
                if c == 'c' {
                    runs.extend(value.map(Rerun::Script));
                }
                break;
            }
        }
    }
    let gnu_shell = runs.is_empty();
    // BSD: options up to the first operand, then the file and the command
    let mut k = 0;
    while let Some(word) = ops.get(k) {
        let t = word.text.as_str();
        if t == "--" {
            k += 1;
            break;
        }
        if t.len() < 2 || !t.starts_with('-') {
            break;
        }
        k += 1;
        if let Some((i, _)) = t.char_indices().skip(1).find(|&(_, c)| "tT".contains(c)) {
            k += usize::from(i + 1 == t.len());
        }
    }
    let command: Vec<&Token> = ops.iter().skip(k + 1).copied().collect();
    if !command.is_empty() {
        runs.push(Rerun::Command(command));
    } else if gnu_shell {
        runs.push(Rerun::ShellInput(Vec::new()));
    }
    runs
}

/// `runuser -u USER [--] cmd …` (util-linux) runs the words after its options; any other form passes its words to a
/// shell, which `su`'s reading in `rereaders` reads (`-c CMD`, the input).
fn user_command<'a>(ops: &[&'a Token]) -> Option<Rerun<'a>> {
    const VALUED: &str = "cgGsuw";
    const LONG: [&str; 7] = [
        "--command",
        "--session-command",
        "--group",
        "--supp-group",
        "--shell",
        "--user",
        "--whitelist-environment",
    ];
    let (mut user, mut k) = (false, 0);
    while let Some(word) = ops.get(k) {
        let t = word.text.as_str();
        k += 1;
        if t == "--" {
            break;
        }
        if t == "-" || !t.starts_with('-') {
            k -= 1;
            break;
        }
        if let Some(long) = t.strip_prefix("--") {
            let name = long.split_once('=').map_or(long, |(n, _)| n);
            let option = LONG
                .iter()
                .find(|o| !name.is_empty() && o[2..].starts_with(name));
            user |= option == Some(&"--user");
            k += usize::from(option.is_some() && !long.contains('='));
            continue;
        }
        if let Some((i, c)) = t.char_indices().skip(1).find(|&(_, c)| VALUED.contains(c)) {
            user |= c == 'u';
            k += usize::from(i + 1 == t.len());
        }
    }
    let rest = ops.get(k..).filter(|rest| user && !rest.is_empty())?;
    Some(Rerun::Command(rest.to_vec()))
}

/// `sg [-] GROUP [-c] COMMAND`: the command, its words joined, is run by `/bin/sh -c`.
fn sg<'a>(ops: &[&'a Token]) -> Option<Rerun<'a>> {
    let mut rest = ops.iter().skip_while(|w| w.text == "-").skip(1);
    let mut words: Vec<&str> = Vec::new();
    for w in rest.by_ref() {
        if !(words.is_empty() && w.text == "-c") {
            words.push(&w.text);
        }
    }
    (!words.is_empty()).then(|| Rerun::Script(words.join(" ")))
}

/// Each operand as a script, the keys `screen -X stuff` types with their newlines (`\n`, `\r`, `^M`, `^J`), and the
/// words from the first that is no option on as the command started.
fn shell_strings<'a>(ops: &[&'a Token], valued: &str) -> Vec<Rerun<'a>> {
    let mut runs: Vec<Rerun> = ops
        .iter()
        .map(|w| {
            let typed = ["\\n", "\\r", "^M", "^J"]
                .iter()
                .fold(w.text.to_string(), |t, key| t.replace(key, "\n"));
            Rerun::Script(typed)
        })
        .collect();
    let mut k = 0;
    while let Some(w) = ops
        .get(k)
        .filter(|w| w.text.len() > 1 && w.text.starts_with('-'))
    {
        k += 1 + usize::from(w.text.ends_with(|c| valued.contains(c)) && !w.text.starts_with("--"));
    }
    if let Some(command) = ops.get(k..).filter(|rest| !rest.is_empty()) {
        runs.push(Rerun::Command(command.to_vec()));
    }
    runs
}
