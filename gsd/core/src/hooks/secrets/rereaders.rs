//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the rescans of `findSecretRead` and `findDebuggerCliSpawn`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! What a command runs besides reading its own operands: the script an `eval` or a shell's `-c` reads, a shell's
//! input, and the command another program starts. The secret scan and the debugger-spawn scan both take a command's
//! reruns from here, so every re-reader reaches both. Upstream's spawn check reads no xargs, find or watch
//! sub-command (#6147); ours does (`[debugger-reads-rereaders]`).
//!
//! gsd-core v1.24.0 #6114 (`scanFindActions`, `scanLaunchedCommand`, `scanWatch`, xargs's sub-command through the
//! wrapper table, ash, fish, csh and tcsh) and #6433 (watch's `-q`/`--equexit` value).

use std::cell::Cell;

use super::command::Command;
use super::programs;
use super::runners;
use super::shell::Token;
use super::written;

/// How many nested scripts the scans read one inside another, how many commands started one by another, and how many
/// `env -S` strings split one out of another (#5514). Past any of them nothing is read: the command is held as too
/// nested (gsd-core v1.24.0 #6136, `readEachWay`), and denied unless a read or a spawn found elsewhere in it is the
/// denial.
pub(super) const MAX_NESTING_DEPTH: usize = 3;

/// What a reader that finds a script or a file name in a command asks of it: the secret scan's read (`scan::SECRET`)
/// or the debugger-spawn check's launch (`debugger::SPAWN`), so a variable, a git setting or a program reaches both
/// scans through one reader.
#[derive(Clone, Copy)]
pub(super) struct Judge {
    /// The read or the launch in a script `depth` scripts deep.
    pub script: fn(&str, usize) -> Option<String>,
    /// The read of a file a value names; a file starts no debugger.
    pub file: fn(&str) -> Option<String>,
}

/// What of a command a scan could not read: past a limit, the scripts or started commands nested in it, or its
/// `env -S` strings; a `$'…'` word with no value to check, one that never closes or does not decode (gsd-core
/// v1.24.0 #5255, `ansi-c-unterminated` and `ansi-c-undecodable`); a `claude` operand whose brace list expands past
/// what the spawn check reads (#6439); a program that runs a command or reads a file it computes (`programs`); or a
/// file the line wrote with text the guard cannot read, then runs (`written`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unread {
    Scripts,
    Splits,
    Unterminated,
    Undecodable,
    Braces,
    Program,
    Written,
}

thread_local! {
    /// What the scan running inside `held` could not read, the first one.
    static HELD: Cell<Option<Unread>> = const { Cell::new(None) };
}

/// Holds `why`: that part is not read, so the command is denied for it unless something else denies it.
pub(super) fn hold(why: Unread) {
    if HELD.get().is_none() {
        HELD.set(Some(why));
    }
}

/// Whether the scan so far holds a `$'…'` word with no value: the secret scan's block, which upstream emits before a
/// launch the spawn check would find.
pub(super) fn holds_unreadable_span() -> bool {
    matches!(HELD.get(), Some(Unread::Unterminated | Unread::Undecodable))
}

/// Whether a script at `depth` is past the limit; a non-empty one is held as too nested (an empty one runs nothing).
pub(super) fn too_deep(script: &str, depth: usize) -> bool {
    let past = depth > MAX_NESTING_DEPTH;
    if past && !script.trim().is_empty() {
        hold(Unread::Scripts);
    }
    past
}

/// Runs the scan `f` with nothing held, and says which limit it found passed, if any.
pub(super) fn held<T>(f: impl FnOnce() -> T) -> (T, Option<Unread>) {
    let outer = HELD.replace(None);
    let out = f();
    (out, HELD.replace(outer))
}

/// The shells that run a script from `-c`, a file operand or their input (a heredoc, a here-string, a pipe). `su`
/// and `runuser` are here for `su [user] -c 'cmd'`.
pub(super) const SHELL_INTERPRETERS: [&str; 11] = [
    "bash", "sh", "zsh", "dash", "ksh", "su", "runuser", "ash", "fish", "csh", "tcsh",
];
/// xargs's option letters that take a value, the rest of the word or else the next word: GNU's and BSD's (`-J`, `-R`,
/// `-S` are BSD's, `-a`, `-d` GNU's).
const XARGS_VALUE_LETTERS: &str = "aEIJLnPRSsd";
/// GNU xargs's option letters whose value is optional: only the rest of the word (`-i` alone takes none).
const XARGS_OPTIONAL_LETTERS: &str = "eil";
/// GNU xargs's long options, each with whether it takes a value (the next word, or after `=`); the others take one
/// only after `=`. getopt_long takes any unambiguous prefix (`--max-a 1`).
const XARGS_LONG: [(&str, bool); 18] = [
    ("arg-file", true),
    ("delimiter", true),
    ("max-args", true),
    ("max-chars", true),
    ("max-procs", true),
    ("process-slot-var", true),
    ("eof", false),
    ("replace", false),
    ("max-lines", false),
    ("null", false),
    ("open-tty", false),
    ("interactive", false),
    ("no-run-if-empty", false),
    ("verbose", false),
    ("show-limits", false),
    ("exit", false),
    ("version", false),
    ("help", false),
];
/// find's actions that run a command, up to a `;` or `+` word.
const FIND_ACTIONS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];
/// procps-ng watch's short options that take a separate value word (`-n 5`; `-n5` carries it).
const WATCH_VALUE_SHORT: &str = "nq";
/// procps-ng watch's long options; getopt_long takes any unambiguous prefix (`--int 1`, `--equ 2`, `--ex`).
const WATCH_LONG_OPTIONS: [&str; 15] = [
    "beep",
    "color",
    "no-color",
    "differences",
    "errexit",
    "chgexit",
    "equexit",
    "exec",
    "help",
    "interval",
    "no-linewrap",
    "precise",
    "no-rerun",
    "no-title",
    "version",
];

/// A shell's long options that take the next word as their value: bash's `--rcfile` and `--init-file`, zsh's
/// `--emulate`, and the ones whose value is a script (`SCRIPT_OPTIONS`).
const SHELL_LONG_VALUED: [&str; 3] = ["--rcfile", "--init-file", "--emulate"];
/// The long options whose value a shell runs as its script: su's and fish's `--command`, su's `--session-command`
/// and fish's `--init-command`.
const SCRIPT_OPTIONS: [&str; 3] = ["--command", "--session-command", "--init-command"];
/// The letters of an option cluster that each take the next word as their value, in turn: `o` and `O` (`-o errexit`,
/// `+O extglob`, `-eo pipefail`) and ksh's `R`.
const SHELL_VALUE_LETTERS: &str = "oOR";

/// A word of letters after a `-` or a `+`: a shell's option cluster.
fn cluster(text: &str) -> Option<&str> {
    let letters = text.strip_prefix(['-', '+'])?;
    (!letters.is_empty() && letters.chars().all(|c| c.is_ascii_alphabetic())).then_some(letters)
}

/// A shell's words as bash, sh, dash, zsh and ksh read them (checked on bash 5.3, zsh 5.9, dash and ksh93): option
/// clusters, a `c` or an `s` anywhere in one (`-lc`, `-cx`, `+c`), each `o`, `O` or `R` letter taking the next word,
/// and long options, up to `--` or `-` or the first other word.
pub(super) struct ShellArgs {
    /// A `c` in a cluster: the first word after the options is the script.
    pub command: bool,
    /// An `s` in a cluster: the script is the input, the words after the options its parameters.
    pub stdin: bool,
    /// The first word after the options: the script, else the script file.
    pub operand: Option<usize>,
}

pub(super) fn shell_args(ops: &[&Token]) -> ShellArgs {
    let (mut command, mut stdin, mut k) = (false, false, 0);
    while let Some(word) = ops.get(k) {
        let text = word.text.as_str();
        k += 1;
        if text == "--" || text == "-" {
            break;
        }
        if text.starts_with("--") {
            k += usize::from(SHELL_LONG_VALUED.contains(&text) || SCRIPT_OPTIONS.contains(&text));
            continue;
        }
        let Some(letters) = cluster(text) else {
            k -= 1;
            break;
        };
        for c in letters.chars() {
            command |= c == 'c';
            stdin |= c == 's';
            k += usize::from(SHELL_VALUE_LETTERS.contains(c));
        }
    }
    ShellArgs {
        command,
        stdin,
        operand: (k < ops.len()).then_some(k),
    }
}

/// The scripts a shell's words can hand it: with a `c` cluster, the first word after the options (`shell_args`); and,
/// so that no shell's grammar hides one, the word after any word that is or ends a `c` cluster (tcsh's, su's and fish's
/// `-c` take the next word whatever it is, and upstream reads the word after any `-…c`), the value of a long option
/// that names a script (`--command X`, `--command=X`) and of fish's `-C`.
pub(super) fn shell_scripts(ops: &[&Token]) -> Vec<String> {
    let args = shell_args(ops);
    let mut found: Vec<&str> = args
        .operand
        .filter(|_| args.command)
        .map(|k| ops[k].text.as_str())
        .into_iter()
        .collect();
    for (k, word) in ops.iter().enumerate() {
        let text = word.text.as_str();
        let attached = SCRIPT_OPTIONS
            .iter()
            .find_map(|o| text.strip_prefix(o)?.strip_prefix('='));
        if let Some(script) = attached {
            found.push(script);
        } else if SCRIPT_OPTIONS.contains(&text)
            || text == "-C"
            || cluster(text).is_some_and(|l| l.contains('c'))
        {
            found.extend(ops.get(k + 1).map(|w| w.text.as_str()));
        }
    }
    // each text once: a script scanned twice would spend the scan budget twice
    let mut seen = std::collections::HashSet::new();
    found
        .into_iter()
        .filter(|s| seen.insert(*s))
        .map(str::to_string)
        .collect()
}

/// What a command runs again.
pub(super) enum Rerun<'a> {
    /// A script a shell reads: an `eval`'s operands joined, a shell's `-c` operand, or the command `watch` joins and
    /// hands `sh -c`.
    Script(String),
    /// A shell given no `-c`, by its operands: it runs a script file or its input (a heredoc, a here-string, a pipe).
    ShellInput(Vec<&'a Token>),
    /// The words of a command another program starts: xargs's sub-command, a find action, `watch -x`'s command.
    Command(Vec<&'a Token>),
    /// A program an interpreter runs from a file the line wrote (`written`), read by `inline`'s literal rule.
    Program(String),
}

/// What `cmd` runs again, `launches` started commands deep. A script is returned at any depth (its scan holds it when
/// it is past the limit); a command started past `MAX_NESTING_DEPTH` launches is held here.
pub(super) fn reruns<'a>(cmd: &Command<'a>, launches: usize) -> Vec<Rerun<'a>> {
    let ops = &cmd.operands;
    let base = cmd.base.as_str();
    let mut runs = if base == "eval" {
        vec![Rerun::Script(joined(ops))]
    } else if SHELL_INTERPRETERS.contains(&base) {
        let mut runs: Vec<Rerun> = shell_scripts(ops).into_iter().map(Rerun::Script).collect();
        if !shell_args(ops).command {
            runs.push(Rerun::ShellInput(ops.clone()));
        }
        // `runuser -u USER cmd` runs words (`runners`)
        runs.extend(runners::reruns(base, ops));
        runs
    } else {
        match base {
            "xargs" => xargs_args(ops)
                .sub
                .map(|sub| Rerun::Command(ops[sub..].to_vec()))
                .into_iter()
                .collect(),
            "find" | "find.exe" => find_actions(ops),
            // the commands a sed script or an awk program runs (`programs`)
            "sed" | "gsed" | "awk" | "gawk" | "mawk" | "nawk" => programs::program(base, ops)
                .map(|p| p.effects.runs.into_iter().map(Rerun::Script).collect())
                .unwrap_or_default(),
            // a `-` after env's `--`: macOS env runs a program `-`, GNU env reads it as `-i` and runs what follows
            "-" => vec![Rerun::Command(ops.clone())],
            "watch" => watch(ops).into_iter().collect(),
            _ => runners::reruns(base, ops),
        }
    };
    // a file the line wrote, run as a script or a program (`written`)
    runs.extend(written::runs(cmd));
    if launches >= MAX_NESTING_DEPTH {
        runs.retain(|run| match run {
            Rerun::Command(words) if !words.is_empty() => {
                hold(Unread::Scripts);
                false
            }
            _ => true,
        });
    }
    runs
}

fn joined(words: &[&Token]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What xargs's options say, read as getopt reads them for GNU and BSD xargs: in a cluster the first letter that
/// takes a value takes the rest of the word, or else the next word (`-tn 1`), up to `--` or the first other word.
#[derive(Default)]
pub(super) struct Xargs {
    /// The index of the sub-command among the operands.
    pub sub: Option<usize>,
    /// Whether `-a`/`--arg-file` replaces its input: `-a -` names stdin, which it does not (`[xargs-arg-file-stdin]`).
    pub arg_file: bool,
    /// The replace string: `-I STR`, `-J STR`, `-i[STR]`, `--replace[=STR]` (`{}` by default).
    pub replace: Option<String>,
    /// The input delimiter of `-d`/`--delimiter`, as written.
    pub delimiter: Option<String>,
}

impl Xargs {
    fn set(&mut self, option: char, value: Option<&str>) {
        match option {
            'a' => self.arg_file |= value != Some("-"),
            'I' | 'J' => self.replace = value.map(str::to_string),
            'i' => self.replace = Some(value.filter(|v| !v.is_empty()).unwrap_or("{}").into()),
            'd' => self.delimiter = value.map(str::to_string),
            _ => {}
        }
    }
}

/// xargs's long option `name` names, or the first of those it is a prefix of.
fn xargs_long(name: &str) -> Option<(&'static str, bool)> {
    let found = XARGS_LONG.iter().find(|(o, _)| *o == name);
    found
        .or_else(|| {
            XARGS_LONG
                .iter()
                .find(|(o, _)| !name.is_empty() && o.starts_with(name))
        })
        .copied()
}

pub(super) fn xargs_args(operands: &[&Token]) -> Xargs {
    let mut x = Xargs::default();
    let mut k = 0;
    while let Some(word) = operands.get(k) {
        let t = word.text.as_str();
        k += 1;
        if t == "--" {
            break;
        }
        if t == "-" || !t.starts_with('-') {
            k -= 1;
            break;
        }
        let value = |k: &mut usize| {
            *k += 1;
            operands.get(*k - 1).map(|v| v.text.as_str())
        };
        if let Some(long) = t.strip_prefix("--") {
            let (name, attached) = long
                .split_once('=')
                .map_or((long, None), |(n, v)| (n, Some(v)));
            let Some((name, takes)) = xargs_long(name) else {
                continue;
            };
            let v = attached.or_else(|| if takes { value(&mut k) } else { None });
            let short = match name {
                "arg-file" => 'a',
                "replace" => 'i',
                "delimiter" => 'd',
                _ => continue,
            };
            x.set(short, v);
            continue;
        }
        for (i, c) in t.char_indices().skip(1) {
            let rest = &t[i + c.len_utf8()..];
            if XARGS_VALUE_LETTERS.contains(c) {
                let v = if rest.is_empty() {
                    value(&mut k)
                } else {
                    Some(rest)
                };
                x.set(c, v);
                break;
            }
            if XARGS_OPTIONAL_LETTERS.contains(c) {
                x.set(c, Some(rest));
                break;
            }
        }
    }
    x.sub = (k < operands.len()).then_some(k);
    x
}

/// The command of each `-exec`, `-execdir`, `-ok` and `-okdir` action.
fn find_actions<'a>(ops: &[&'a Token]) -> Vec<Rerun<'a>> {
    let mut runs = Vec::new();
    let mut i = 0;
    while i < ops.len() {
        if FIND_ACTIONS.contains(&ops[i].text.as_str()) {
            let end = ops[i + 1..]
                .iter()
                .position(|w| w.text == ";" || w.text == "+")
                .map_or(ops.len(), |p| i + 1 + p);
            runs.push(Rerun::Command(ops[i + 1..end].to_vec()));
            i = end;
        }
        i += 1;
    }
    runs
}

/// watch's long option `name` names, or none when it names none or more than one.
fn watch_long_option(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return None;
    }
    if let Some(exact) = WATCH_LONG_OPTIONS.iter().find(|o| **o == name) {
        return Some(exact);
    }
    let mut prefixed = WATCH_LONG_OPTIONS.iter().filter(|o| o.starts_with(name));
    match (prefixed.next(), prefixed.next()) {
        (Some(one), None) => Some(one),
        _ => None,
    }
}

/// `watch [options] command…`: without `-x`/`--exec` the words are joined and run by `sh -c` (their quotes are removed
/// a second time), with it they are the command.
fn watch<'a>(ops: &[&'a Token]) -> Option<Rerun<'a>> {
    let (mut exec, mut k) = (false, 0);
    while let Some(word) = ops.get(k) {
        let text = word.text.as_str();
        if text == "--" {
            k += 1;
            break;
        }
        if !text.starts_with('-') || text == "-" {
            break;
        }
        k += 1;
        if let Some(long) = text.strip_prefix("--") {
            let (name, attached) = long
                .split_once('=')
                .map_or((long, false), |(n, _)| (n, true));
            match watch_long_option(name) {
                Some("exec") => exec = true,
                Some("interval" | "equexit") if !attached => k += 1,
                _ => {}
            }
            continue;
        }
        for (i, c) in text.char_indices().skip(1) {
            // `-d[VALUE]`: an optional value is attached, so the rest of the word is not options
            if c == 'd' {
                break;
            }
            if c == 'x' {
                exec = true;
            }
            if WATCH_VALUE_SHORT.contains(c) {
                k += usize::from(i + 1 == text.len());
                break;
            }
        }
    }
    let rest = ops.get(k..).filter(|rest| !rest.is_empty())?;
    Some(if exec {
        Rerun::Command(rest.to_vec())
    } else {
        Rerun::Script(joined(rest))
    })
}
