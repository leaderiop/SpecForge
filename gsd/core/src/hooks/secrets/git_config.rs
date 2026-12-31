//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the #5045 `-c` scan of `findSecretRead`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The git settings whose value git runs as a command or reads as a file, however they are set: `git -c`,
//! `--config-env` (from the variable the command sets), `GIT_CONFIG_PARAMETERS`, and `GIT_CONFIG_KEY_n` with
//! `GIT_CONFIG_VALUE_n`. A command goes through the shell reader, as git hands it to `sh -c`; a value that names a
//! secret is a read of it (`commit.template`, `include.path`). An `ext::` remote runs its command too. Upstream reads
//! only `alias.x=!…` and `diff.external`. The keys are from git-config(1).

use super::rereaders::{Unread, hold};
use super::scan::Found;
use super::shell::Token;

/// Whether git runs `key`'s value (lower case) as a shell command: a pager, an editor, ssh, a diff or merge driver, a
/// filter, a credential helper, the fsmonitor hook, an askpass, a proxy, a gpg program.
fn runs_value(key: &str) -> bool {
    let parts: Vec<&str> = key.split('.').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    matches!(
        key,
        "core.pager"
            | "core.editor"
            | "sequence.editor"
            | "core.sshcommand"
            | "diff.external"
            | "core.fsmonitor"
            | "core.askpass"
            | "core.gitproxy"
            | "gpg.program"
    ) || first == "pager"
        || (first == "diff" && matches!(last, "textconv" | "command"))
        || (first == "merge" && last == "driver")
        || (first == "filter" && matches!(last, "clean" | "smudge" | "process"))
        || (first == "credential" && last == "helper")
        || (first == "gpg" && last == "program")
}

/// What a setting `key` = `value` reads or launches: the value as a command git runs (an alias given as `git <value>`,
/// a credential helper as `git credential-<value>`), a value naming a secret file, or an `ext::` remote. Whether it
/// reads.
pub(super) fn setting_read(key: &str, value: &str, depth: usize, found: &mut Found) -> bool {
    let key = key.to_ascii_lowercase();
    if ext_read(value, depth, found)
        || key
            .strip_prefix("url.")
            .is_some_and(|url| ext_read(url, depth, found))
    {
        return true;
    }
    // a setting git does not run may name a file it reads (`commit.template`, `include.path`)
    if !key.starts_with("alias.") && !runs_value(&key) {
        return found.file(value);
    }
    let script = if let Some(shell) = value.strip_prefix('!') {
        shell.to_string()
    } else if key.starts_with("alias.") {
        format!("git {value}")
    } else if key.starts_with("credential") && !value.starts_with('/') {
        format!("git credential-{value}")
    } else {
        value.to_string()
    };
    found.script(&script, depth + 1)
}

/// What an `ext::` remote's command reads or launches: its words split at unescaped blanks, `% ` a blank inside one and
/// `%%` a `%` (git-remote-ext(1)), each passed to the shell reader quoted. Whether it reads.
pub(super) fn ext_read(url: &str, depth: usize, found: &mut Found) -> bool {
    url.strip_prefix("ext::")
        .and_then(ext_line)
        .is_some_and(|line| found.script(&line, depth + 1))
}

/// An `ext::` remote's command as a shell line, each word quoted.
fn ext_line(command: &str) -> Option<String> {
    let mut words = vec![String::new()];
    let mut cs = command.chars();
    while let Some(c) = cs.next() {
        match c {
            '%' => match cs.next() {
                Some(' ') => words.last_mut()?.push(' '),
                Some('%') => words.last_mut()?.push('%'),
                Some(other) => {
                    words.last_mut()?.push('%');
                    words.last_mut()?.push(other);
                }
                None => {}
            },
            ' ' => words.push(String::new()),
            _ => words.last_mut()?.push(c),
        }
    }
    let line: Vec<String> = words
        .iter()
        .filter(|w| !w.is_empty())
        .map(|w| format!("'{}'", w.replace('\'', r"'\''")))
        .collect();
    Some(line.join(" "))
}

/// What a `--config-env=KEY=VAR` setting reads or launches, the value being `VAR` as the command's own assignments set
/// it; a judged key whose variable is set elsewhere is held, as its command cannot be read. Whether it reads.
pub(super) fn config_env_read(
    setting: &str,
    assigns: &[&Token],
    depth: usize,
    found: &mut Found,
) -> bool {
    let Some((key, var)) = setting.rsplit_once('=') else {
        return false;
    };
    let value = assigns.iter().rev().find_map(|a| {
        a.text
            .split_once('=')
            .filter(|(name, _)| *name == var)
            .map(|(_, value)| value)
    });
    match value {
        Some(value) => setting_read(key, value, depth, found),
        None => {
            let key = key.to_ascii_lowercase();
            if runs_value(&key) || key.starts_with("alias.") {
                hold(Unread::Program);
            }
            false
        }
    }
}

/// What a variable that carries git settings reads or launches: `GIT_CONFIG_PARAMETERS`, each `'key'='value'` (or the
/// older `'key=value'`) in it, and `GIT_CONFIG_VALUE_n` as the value of any key. Whether it reads.
pub(super) fn variable_read(name: &str, value: &str, depth: usize, found: &mut Found) -> bool {
    if name.starts_with("GIT_CONFIG_VALUE_") {
        return found.file(value)
            || ext_read(value, depth, found)
            || found.script(value.strip_prefix('!').unwrap_or(value), depth + 1);
    }
    if name != "GIT_CONFIG_PARAMETERS" {
        return false;
    }
    let quoted = parameters(value);
    let mut k = 0;
    while k < quoted.len() {
        let (key, value) = match (&quoted[k], quoted.get(k + 1)) {
            ((text, true), Some((value, _))) => {
                k += 2;
                (text.clone(), value.clone())
            }
            ((text, _), _) => {
                k += 1;
                match text.split_once('=') {
                    Some((key, value)) => (key.to_string(), value.to_string()),
                    None => continue,
                }
            }
        };
        if setting_read(&key, &value, depth, found) {
            return true;
        }
    }
    false
}

/// The single-quoted strings of `GIT_CONFIG_PARAMETERS` (`'\''` a quote inside one), each with whether `=` follows it,
/// so the next one is its value.
fn parameters(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut cs = text.chars().peekable();
    while let Some(c) = cs.next() {
        if c != '\'' {
            continue;
        }
        let mut s = String::new();
        loop {
            match cs.next() {
                Some('\'') => {
                    if cs.peek() == Some(&'\\') {
                        cs.next();
                        cs.next();
                        cs.next();
                        s.push('\'');
                        continue;
                    }
                    break;
                }
                Some(c) => s.push(c),
                None => break,
            }
        }
        let keyed = cs.peek() == Some(&'=');
        if keyed {
            cs.next();
        }
        out.push((s, keyed));
    }
    out
}
