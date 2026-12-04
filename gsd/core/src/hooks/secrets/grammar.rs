//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`SHELL_INTERPRETERS`, `GIT_GLOBAL_VALUE_OPTIONS`, `GIT_GLOBAL_FLAGS`, `GIT_GLOBAL_EQUALS_FORM_OPTIONS`, `ASSIGNMENT_PREFIX_RE`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The grammar of the words before and around a command that the kernel's commit fact reads too: the shell reserved
//! words and assignments before a command, a shell's own options (where its `-c` script is), and git's global options.
//! The kernel compiles this file and `wrappers` as modules of its own (`crates/app/ops/src/authoring/hook/facts.rs`,
//! through `#[path]`), so the commit fact and the secret guard step over the same words; it holds no `use` and nothing
//! of the guard's tokens.

/// bash's reserved words that may stand before a simple command where a command starts (`{` is a separator here, and
/// `time` a wrapper).
pub(super) const RESERVED: [&str; 9] = [
    "!", "if", "then", "else", "elif", "while", "until", "do", "coproc",
];

/// The variable a word sets and the value it gives it: `NAME=value`, `NAME+=value`, `NAME[sub]=value` (upstream's
/// `ASSIGNMENT_PREFIX_RE`), which bash, zsh and ksh take before a command as they take a plain one.
pub(crate) fn assignment(text: &str) -> Option<(&str, &str)> {
    let eq = text.bytes().position(|b| b == b'=')?;
    let (left, value) = (&text[..eq], &text[eq + 1..]);
    let left = left.strip_suffix('+').unwrap_or(left);
    let name = match left.split_once('[') {
        Some((name, sub)) if sub.ends_with(']') && !sub[..sub.len() - 1].contains(']') => name,
        Some(_) => return None,
        None => left,
    };
    let valid = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some((name, value))
}

/// The shells that run a script from `-c`, a file operand or their input (a heredoc, a here-string, a pipe). `su`
/// and `runuser` are here for `su [user] -c 'cmd'`.
pub(super) const SHELL_INTERPRETERS: [&str; 11] = [
    "bash", "sh", "zsh", "dash", "ksh", "su", "runuser", "ash", "fish", "csh", "tcsh",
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
    let letters = text.strip_prefix('-').or_else(|| text.strip_prefix('+'))?;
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

/// `ops`, a shell's words after its name, read as `ShellArgs`.
pub(super) fn shell_args<T: AsRef<str>>(ops: &[T]) -> ShellArgs {
    let (mut command, mut stdin, mut k) = (false, false, 0);
    while let Some(word) = ops.get(k) {
        let text = word.as_ref();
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
pub(super) fn shell_scripts<T: AsRef<str>>(ops: &[T]) -> Vec<String> {
    let args = shell_args(ops);
    let mut found: Vec<&str> = args
        .operand
        .filter(|_| args.command)
        .map(|k| ops[k].as_ref())
        .into_iter()
        .collect();
    for (k, word) in ops.iter().enumerate() {
        let text = word.as_ref();
        // every script option and cluster starts so
        if !text.starts_with(['-', '+']) {
            continue;
        }
        let attached = SCRIPT_OPTIONS
            .iter()
            .find_map(|o| text.strip_prefix(o)?.strip_prefix('='));
        if let Some(script) = attached {
            found.push(script);
        } else if SCRIPT_OPTIONS.contains(&text)
            || text == "-C"
            || cluster(text).is_some_and(|l| l.contains('c'))
        {
            found.extend(ops.get(k + 1).map(AsRef::as_ref));
        }
    }
    if found.len() < 2 {
        return found.into_iter().map(str::to_string).collect();
    }
    // each text once: a script scanned twice would spend the scan budget twice
    let mut seen = std::collections::HashSet::new();
    found
        .into_iter()
        .filter(|s| seen.insert(*s))
        .map(str::to_string)
        .collect()
}

/// git's global options whose value is the next word; `--opt=value` is one word. With the flags and the `=` forms
/// below: every option git(1) lists (at 2.54) after which git runs the subcommand that follows, and the hidden
/// `--shallow-file`. The others (`--version`, `--help`, a bare `--exec-path`, `--html-path`, `--list-cmds=`) run none,
/// and a reader fails closed on any option no table holds. git takes `-C`, `-c` and `--shallow-file` only with the
/// separate word.
pub(super) const GIT_GLOBAL_VALUE_OPTIONS: [&str; 8] = [
    "-C",
    "-c",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--config-env",
    "--attr-source",
    "--shallow-file",
];

/// git's global options that take no value.
pub(super) const GIT_GLOBAL_FLAGS: [&str; 13] = [
    "-p",
    "--paginate",
    "-P",
    "--no-pager",
    "--no-replace-objects",
    "--no-lazy-fetch",
    "--no-optional-locks",
    "--no-advice",
    "--bare",
    "--literal-pathspecs",
    "--glob-pathspecs",
    "--noglob-pathspecs",
    "--icase-pathspecs",
];

/// git's global options that also take their value attached, as `--opt=value`; a bare `--exec-path` prints the path
/// and exits.
pub(super) const GIT_GLOBAL_EQUALS_FORM_OPTIONS: [&str; 6] = [
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--config-env",
    "--attr-source",
    "--exec-path",
];

/// The index of `sub` in `words`, git's words after its name, when some reading of git's global options puts the
/// subcommand there. A value option takes the next word, a flag and an `--opt=value` word none; an option neither
/// table holds may take the next word or not (git before 2.42 took `--super-prefix <path>`; git-cmd.js takes one after
/// `--html-path`), so both readings are walked: the guard that looks for `add` and the commit fact that looks for
/// `commit` are never looser than either reading.
pub(crate) fn git_subcommand<T: AsRef<str>>(words: &[T], sub: &str) -> Option<usize> {
    // where a reading of the words before can stand; each step goes forward, so one sweep visits them in order
    let mut reach = vec![false; words.len() + 2];
    reach[0] = true;
    for (at, word) in words.iter().enumerate() {
        let word = word.as_ref();
        if !reach[at] {
            continue;
        }
        if word == sub {
            return Some(at);
        }
        if !word.starts_with('-') {
            continue;
        }
        let value = GIT_GLOBAL_VALUE_OPTIONS.contains(&word);
        reach[at + 1 + usize::from(value)] = true;
        if !value && !GIT_GLOBAL_FLAGS.contains(&word) && !word.contains('=') {
            reach[at + 2] = true;
        }
    }
    None
}
