//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`reconstructedScript`, `reconstructedProcsub`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! What a command hands the next one: the text it prints into a pipe or a process substitution, which a shell there
//! runs as its script.
//!
//! gsd-core v1.24.0 #6182 (`catPrintedText`, `passesStdinThrough`, `pipeSourceText`, `commandWords`,
//! `hereStringTargets`): a bare `cat` or `tee` prints the heredoc or here-string it is given, and a `tee` or a bare
//! `cat` with nothing fed to it passes the text piped into it on. #6433 and #6114 (`scanXargsPipe`,
//! `judgeStdinWords`, `xargsUnquoted`, `xargsReplaceStr`, `scanXargsShellScripts`, `splitOutsideParams`): the words
//! of a here-string or heredoc fed to xargs are its input names, as the words piped into it are, each also as xargs
//! hands it on (quotes removed), and a shell sub-command runs each as its script or in place of the replace string.
//! Ours reads `-a -` as stdin; upstream reads any `-a` as a file (`[xargs-arg-file-stdin]`). #5825
//! (`requestItemSecretRead`, `ghFieldOption`, `GH_VALUE_SHORT_FLAGS`, `HTTPIE_FILE_ITEM_RE`): the file a gh api `-F`
//! field or an httpie item names after an `@` is opened and sent; the keyword before it (`skipShellKeywords`) is
//! stepped over by `command::resolve`, for every command.

use super::command::{Command, NON_READING, listed, resolve};
use super::grammar::{SHELL_INTERPRETERS, shell_args, shell_scripts};
use super::names::{last_segment, names_secret_operand};
use super::params;
use super::printf;
use super::rereaders::xargs_args;
use super::scan::{Found, Segments, operand_names_secret, operand_secret};
use super::shell::{Kind, Token, tokenize};
use super::written;

/// What a segment feeds its command on stdin besides a pipe: its heredoc bodies and here-strings.
#[derive(Clone, Copy, Default)]
pub(super) struct Input<'a> {
    pub heredocs: &'a [&'a Token],
    pub here_strings: &'a [String],
}

impl Input<'_> {
    /// The texts the feeds hand stdin, each on its own (the shell feeds the last), or none when nothing is fed.
    pub(super) fn texts(self) -> Option<Vec<String>> {
        let parts: Vec<String> = self
            .heredocs
            .iter()
            .map(|h| h.text.to_string())
            .chain(self.here_strings.iter().cloned())
            .collect();
        (!parts.is_empty()).then_some(parts)
    }
}

/// The words of a segment's command: a redirection's target (`<<< text`, `> file`) is not an operand.
pub(super) fn command_words<'a>(tokens: &[&'a Token]) -> Vec<&'a Token> {
    let mut words = Vec::new();
    command_words_into(tokens, &mut words);
    words
}

/// `command_words` into `words`, cleared first: a scan reuses one buffer for every segment of a line.
pub(super) fn command_words_into<'a>(tokens: &[&'a Token], words: &mut Vec<&'a Token>) {
    words.clear();
    let mut k = 0;
    while let Some(&t) = tokens.get(k) {
        k += 1;
        if t.kind == Kind::Op {
            k += usize::from(!t.dup && tokens.get(k).is_some_and(|n| n.kind == Kind::Word));
        } else if t.kind == Kind::Word {
            words.push(t);
        }
    }
}

/// The here-string targets of a segment's tokens: the word after each `<<<`.
pub(super) fn here_string_targets(tokens: &[&Token]) -> Vec<String> {
    tokens
        .windows(2)
        .filter(|w| w[0].kind == Kind::Op && !w[0].dup && w[0].text.ends_with("<<<"))
        .filter(|w| w[1].kind == Kind::Word)
        .map(|w| w[1].text.to_string())
        .collect()
}

/// What a segment feeds its command on stdin as strings: its here-strings, and what a `<` (or `0<`) from a process
/// substitution prints, each on its own.
pub(super) fn fed_strings(tokens: &[&Token]) -> Vec<String> {
    let mut fed = here_string_targets(tokens);
    for w in tokens.windows(2) {
        if w[0].kind == Kind::Op
            && !w[0].dup
            && matches!(w[0].text.as_str(), "<" | "0<")
            && let Some(texts) = w[1]
                .procsub
                .as_deref()
                .map_or_else(|| written::known(&w[1].text), procsub_printed)
        {
            fed.extend(texts);
        }
    }
    fed
}

/// The texts segment `s`'s stdin may hold: its heredoc bodies and here-strings, and the text piped into it.
pub(super) fn input_texts(input: Input, s: usize, segs: &Segments) -> Vec<String> {
    let mut texts = input.texts().unwrap_or_default();
    texts.extend(piped_text(s, segs).unwrap_or_default());
    texts
}

/// The scripts a shell given no `-c` runs, by its operands: the script file (a `<( )` rebuilt), else its input. `-s`
/// keeps the input as the script, and the operands after it are its positional parameters (gsd-core v1.24.0 #6182).
/// The walk reads a shell's input from here, for the secret read and the debugger launch alike.
pub(super) fn shell_input_texts(
    operands: &[&Token],
    input: Input,
    s: usize,
    segs: &Segments,
) -> Vec<String> {
    let args = shell_args(operands);
    let file = args
        .operand
        .filter(|_| !args.stdin)
        .map(|k| operands[k])
        .filter(|f| !is_stdin_path(&f.text));
    match file {
        Some(f) => match f.procsub.as_deref() {
            Some(inner) => procsub_printed(inner).unwrap_or_default(),
            None => written::texts(&f.text),
        },
        None => {
            held_cat(s, segs);
            input_texts(input, s, segs)
        }
    }
}

/// Holds the shell input a `cat FILE… |` before segment `s` prints, when the line wrote a file there with text the
/// guard cannot read (`written::texts`); the text it can read is `printed`'s.
fn held_cat(s: usize, segs: &Segments) {
    let (Some("|" | "|&"), Some(prev)) = segs.preceding(s) else {
        return;
    };
    let words = segs.words_of(prev);
    let mut split = Vec::new();
    if let Some(cmd) = resolve(&words, &mut split).filter(|c| c.base == "cat") {
        for w in cmd.operands.iter().filter(|w| !w.text.starts_with('-')) {
            written::texts(&w.text);
        }
    }
}

/// The script `source` or `.` runs from `word`: what it is fed when the word names stdin, what a `<( )` prints, the
/// text the line wrote to a file (`written`); a file's name the secret scan judges as an operand too.
pub(super) fn sourced_texts(word: &Token, input: Input, s: usize, segs: &Segments) -> Vec<String> {
    if is_stdin_path(&word.text) {
        return input_texts(input, s, segs);
    }
    match word.procsub.as_deref() {
        Some(inner) => procsub_printed(inner).unwrap_or_default(),
        None => written::texts(&word.text),
    }
}

/// Whether `path` names stdin: `/dev/stdin`, `/dev/fd/0`, or Linux's `/proc/self/fd/0`.
pub(super) fn is_stdin_path(path: &str) -> bool {
    matches!(path, "/dev/stdin" | "/dev/fd/0" | "/proc/self/fd/0")
}

/// What a bare `cat` prints: its stdin, fed by a heredoc or here-string, unless a file operand other than `-` (or a
/// name of stdin) means it reads no stdin.
fn cat_printed(cmd: &Command, input: Input) -> Option<Vec<String>> {
    let stdin = |w: &&Token| w.text == "-" || is_stdin_path(&w.text);
    let mut named = cmd
        .operands
        .iter()
        .copied()
        .filter(|w| !w.text.starts_with('-') || stdin(w))
        .peekable();
    if named.peek().is_some() && !named.any(|w| stdin(&w)) {
        return written_cat(cmd);
    }
    input.texts()
}

/// What `cat FILE…` prints when the line wrote each file with text the guard reads (`written`): each reading of each,
/// one after another.
fn written_cat(cmd: &Command) -> Option<Vec<String>> {
    let mut all = vec![String::new()];
    for w in cmd.operands.iter().filter(|w| !w.text.starts_with('-')) {
        let texts = written::known(&w.text)?;
        all = all
            .iter()
            .flat_map(|a| texts.iter().map(move |t| format!("{a}{t}")))
            .take(8)
            .collect();
    }
    Some(all)
}

/// What segment `s`'s command prints to its stdout when the guard can read it: what `printed` reads, what a bare `cat`
/// or a `tee` passes on from the pipe into it, and nothing for no command (`> f` empties `f`).
pub(super) fn stdout_text(
    words: &[&Token],
    input: Input,
    s: usize,
    segs: &Segments,
) -> Option<Vec<String>> {
    if words.is_empty() {
        return Some(vec![String::new()]);
    }
    let mut split = Vec::new();
    let cmd = resolve(words, &mut split)?;
    // echo ends its line, which `printed` leaves off for a shell that reads it whole; a file appended to keeps it
    let newline = cmd.base == "echo"
        && !cmd
            .operands
            .iter()
            .take_while(|w| w.text.len() > 1 && w.text.starts_with('-'))
            .any(|w| w.text[1..].chars().all(|c| "neE".contains(c)) && w.text.contains('n'));
    let printed = printed(words, input).map(|texts| {
        texts
            .into_iter()
            .map(|t| if newline { t + "\n" } else { t })
            .collect()
    });
    printed.or_else(|| {
        let passes_on = input.texts().is_none()
            && (cmd.base == "tee"
                || cmd.base == "cat" && cmd.operands.iter().all(|w| w.text.starts_with('-')));
        passes_on.then(|| piped_text(s, segs)).flatten()
    })
}

/// The texts `words` print, which a shell or xargs may read from a pipe or a process substitution: what echo and
/// printf print (one text per shell that prints it differently, `printf`), and what a bare `cat` or a `tee` prints
/// from the heredoc or here-string fed to it. Any other source (`cat gen.sh`, `curl …`) is not knowable.
pub(super) fn printed(words: &[&Token], input: Input) -> Option<Vec<String>> {
    let mut split = Vec::new();
    let cmd = resolve(words, &mut split)?;
    let ops: Vec<&str> = cmd.operands.iter().map(|w| w.text.as_str()).collect();
    match cmd.base.as_bytes() {
        b"cat" => cat_printed(&cmd, input),
        // tee prints its stdin; the files it names are outputs
        b"tee" => input.texts(),
        b"echo" => {
            let skip = cmd
                .operands
                .iter()
                .take_while(|w| {
                    w.text.len() > 1
                        && w.text.starts_with('-')
                        && w.text[1..].chars().all(|c| "neE".contains(c))
                })
                .count();
            Some(printf::echo(&ops[skip..]))
        }
        b"printf" => printf::printf(&ops),
        _ => None,
    }
}

/// What the first command of a process substitution (`<(…)`) prints, with the heredocs and here-strings it opens.
pub(super) fn procsub_printed(inner: &str) -> Option<Vec<String>> {
    let (tokens, _) = tokenize(inner);
    let first: Vec<&Token> = tokens
        .iter()
        .take_while(|t| t.kind != Kind::Sep)
        .filter(|t| t.kind != Kind::Heredoc)
        .collect();
    // a body opened on the first line follows that line's newline separator
    let seg = first.first().map(|t| t.seg);
    let heredocs: Vec<&Token> = tokens
        .iter()
        .filter(|t| t.kind == Kind::Heredoc && Some(t.seg) == seg)
        .collect();
    let here_strings = here_string_targets(&first);
    let input = Input {
        heredocs: &heredocs,
        here_strings: &here_strings,
    };
    printed(&command_words(&first), input)
}

/// The texts piped into segment `s`, when they are knowable: what the nearest segment before the pipe prints, read
/// through a `tee` or a bare `cat` that only passes on the text piped into it. Each step goes to an earlier segment.
pub(super) fn piped_text(s: usize, segs: &Segments) -> Option<Vec<String>> {
    let mut seg = s;
    loop {
        let (op, prev) = segs.preceding(seg);
        if !matches!(op, Some("|" | "|&")) {
            return None;
        }
        let prev = prev?;
        let tokens = segs.tokens_of(prev);
        let here_strings = here_string_targets(tokens);
        let input = Input {
            heredocs: segs.heredocs_of(prev),
            here_strings: &here_strings,
        };
        let words = command_words(tokens);
        if let Some(text) = printed(&words, input) {
            return Some(text);
        }
        let mut split = Vec::new();
        let cmd = resolve(&words, &mut split)?;
        let passes_on = input.texts().is_none()
            && (cmd.base == "tee"
                || cmd.base == "cat"
                    && cmd
                        .operands
                        .iter()
                        .all(|w| w.text.starts_with('-') || is_stdin_path(&w.text)));
        if !passes_on {
            return None;
        }
        seg = prev;
    }
}

/// A word xargs reads on stdin as it hands it to the sub-command: quotes and backslashes removed (#6114).
fn xargs_unquoted(text: &str) -> String {
    text.chars().filter(|c| !"\"'\\".contains(*c)).collect()
}

/// The words xargs reads from `text`: split at blanks, at NULs (`-0`) and at the `-d` delimiter, and each whole line
/// too, which `-I`, `-L` and `-d` hand on as one word. The delimiter's escapes are printf's (`-d '\n'`, `-d '\x2c'`).
fn xargs_words(text: &str, delimiter: Option<&str>) -> Vec<String> {
    let delimiter = delimiter.and_then(|d| {
        let decoded = printf::printf(&["%b", d])?.into_iter().next()?;
        decoded.chars().next()
    });
    let mut words = Vec::new();
    for line in text.split(|c| c == '\n' || c == '\0' || Some(c) == delimiter) {
        let fields = params::split_outside(line);
        if fields.len() > 1 {
            words.push(line.trim().to_string());
        }
        words.extend(fields);
    }
    words
}

/// `… | xargs [-I STR] SHELL -c [SCRIPT]`: each word xargs reads, as it hands it on, is the script (no script, or
/// the script is the replace string), or takes the replace string's place in it. Whether one reads.
fn xargs_shell_scripts(
    shell_operands: &[&Token],
    replace: Option<&str>,
    words: &[String],
    depth: usize,
    found: &mut Found,
) -> bool {
    let scripts = shell_scripts(shell_operands);
    if scripts.is_empty() && !shell_args(shell_operands).command {
        return false;
    }
    // a `-c` with no script after it runs each word xargs hands on
    let scripts: Vec<Option<&str>> = if scripts.is_empty() {
        vec![None]
    } else {
        scripts.iter().map(|s| Some(s.as_str())).collect()
    };
    for w in words {
        let word = xargs_unquoted(w);
        for &script in &scripts {
            let text = match (script, replace) {
                (None, _) => word.clone(),
                (Some(s), Some(r)) if s == r => word.clone(),
                (Some(s), Some(r)) if !r.is_empty() && s.contains(r) => s.replace(r, &word),
                _ => continue,
            };
            if found.script(&text, depth + 1) {
                return true;
            }
        }
    }
    false
}

/// The names xargs reads on stdin, judged as its sub-command's operands: the words of a here-string or heredoc fed
/// to it, else of the command piped into it (`find … | xargs cat`); a shell sub-command runs each word, or its
/// script with the word in place of the replace string (#6114, #6433). Read only where stdin holds the names: `-a
/// FILE` replaces it, and a sub-command that reads nothing as written (`xargs ls`, not `xargs sudo ls`) reads none.
/// Whether one is read.
pub(super) fn xargs_input(
    operands: &[&Token],
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
    found: &mut Found,
) -> bool {
    let args = xargs_args(operands);
    let Some(sub) = args.sub else {
        return false;
    };
    if args.arg_file
        || NON_READING.contains(&last_segment(&operands[sub].text).to_lowercase().as_str())
    {
        return false;
    }
    let mut split = Vec::new();
    let started = resolve(&operands[sub..], &mut split);
    let shell = started
        .as_ref()
        .filter(|c| listed(&SHELL_INTERPRETERS, &c.base));
    let replace = args.replace.as_deref();
    let judge = |words: &[String], found: &mut Found| {
        shell.is_some_and(|sh| xargs_shell_scripts(&sh.operands, replace, words, depth, found))
            // the denial names the word xargs reads as written, as upstream's does (#6132)
            || found.read(
                words
                    .iter()
                    .find(|w| {
                        operand_secret(w).is_some() || operand_names_secret(&xargs_unquoted(w))
                    })
                    .cloned(),
            )
    };
    let words = |text: &str| xargs_words(text, args.delimiter.as_deref());
    let fed: Vec<String> = input
        .here_strings
        .iter()
        .map(String::as_str)
        .chain(input.heredocs.iter().map(|h| h.text.as_str()))
        .flat_map(words)
        .collect();
    if judge(&fed, found) {
        return true;
    }
    let (op, prev) = segs.preceding(s);
    if !matches!(op, Some("|" | "|&")) {
        return false;
    }
    // what is piped in, when it is knowable, else the names the command before the pipe is given (`find … | xargs`)
    if let Some(texts) = piped_text(s, segs) {
        return texts.iter().any(|t| judge(&words(t), found));
    }
    let Some(prev) = prev else {
        return false;
    };
    let piped_words = segs.words_of(prev);
    let mut piped_split = Vec::new();
    let Some(piped) = resolve(&piped_words, &mut piped_split) else {
        return false;
    };
    judge(
        &piped
            .operands
            .iter()
            .map(|w| w.text.to_string())
            .collect::<Vec<_>>(),
        found,
    )
}

/// Whether `path`, or a variant of its `${…}` defaults (upstream's `namesSecretVariant`, #6132), names a secret file.
fn names_secret_variant(path: &str) -> bool {
    names_secret_operand(path) || params::matching(path, names_secret_operand).is_some()
}

/// gh api's short options that take a value: in a cluster the rest of the word is that option's value.
const GH_VALUE_SHORT: &str = "HXqtpf";
/// httpie's item separators that name a file after them, the longer before the shorter they begin with.
const HTTPIE_FILE_SEPARATORS: [&str; 5] = ["==@", ":=@", "=@", ":@", "@"];

/// How `-F` reaches a gh word: `Some(Some(value))` attached (`-Fk=v`, `-F=k=v`, `-iFk=v`), `Some(None)` when the
/// value is the next word (`-F`, `-iF`), `None` when the word carries no `-F`. The first `F` of a letter run decides,
/// so the scan is linear.
fn gh_field_option(text: &str) -> Option<Option<&str>> {
    if !text.starts_with('-') || text.starts_with("--") {
        return None;
    }
    for (i, c) in text.char_indices().skip(1) {
        if c == 'F' {
            let rest = &text[i + 1..];
            return Some((!rest.is_empty()).then(|| rest.strip_prefix('=').unwrap_or(rest)));
        }
        if !c.is_ascii_alphanumeric() || GH_VALUE_SHORT.contains(c) {
            return None;
        }
    }
    None
}

/// The path of an httpie request item that sends a file (`k=@f`, `k:=@f`, `k==@f`, `Header:@f`, `k@f`): the item
/// splits at its first separator, which a backslash in the key escapes (upstream's `HTTPIE_FILE_ITEM_RE`).
fn httpie_file(item: &str) -> Option<&str> {
    let b = item.as_bytes();
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        match c {
            b'=' | b':' | b'@' => break,
            // `\.` escapes any character but a line end
            b'\\' if b.get(i + 1).is_none_or(|n| matches!(n, b'\n' | b'\r')) => return None,
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    let rest = item.get(i..)?;
    let sep = HTTPIE_FILE_SEPARATORS
        .iter()
        .find(|s| rest.starts_with(**s))?;
    Some(&rest[sep.len()..]).filter(|path| !path.is_empty())
}

/// The word that makes `gh api` or httpie open a secret file and send it (#5825): gh's `-F`/`--field` value
/// `key=@path` (`-f`/`--raw-field` never reads a file, `@-` is stdin), and an httpie item past the URL. The word is
/// the one upstream names: the `-F` word, or the item.
pub(super) fn request_item(cmd: &Command) -> Option<String> {
    let ops = &cmd.operands;
    match cmd
        .base
        .strip_suffix(".exe")
        .unwrap_or(&cmd.base)
        .as_bytes()
    {
        b"gh" if ops.first().is_some_and(|w| w.text == "api") => {
            ops.iter().enumerate().skip(1).find_map(|(k, word)| {
                let text = word.text.as_str();
                let next = || ops.get(k + 1).map(|v| v.text.as_str());
                let field = match (text, gh_field_option(text)) {
                    ("--field", _) | (_, Some(None)) => next(),
                    (_, Some(Some(value))) => Some(value),
                    _ => text.strip_prefix("--field="),
                };
                let (_, value) = field?.split_once('=')?;
                let path = value.strip_prefix('@').filter(|p| *p != "-")?;
                names_secret_variant(path).then(|| text.to_string())
            })
        }
        b"http" | b"https" => {
            // `http [METHOD] URL [ITEM…]`: the URL is not an item (`http example.com/a@.env` reads nothing)
            let positionals: Vec<&str> = ops
                .iter()
                .map(|w| w.text.as_str())
                .filter(|t| !t.starts_with('-'))
                .collect();
            let url = usize::from(
                positionals
                    .first()
                    .is_some_and(|m| !m.is_empty() && m.bytes().all(|c| c.is_ascii_alphabetic())),
            );
            positionals
                .iter()
                .enumerate()
                .filter(|&(i, _)| i != url)
                .find(|(_, item)| {
                    // `file@path;type=mime` and `;filename=` follow the path after a `;`: both readings are judged
                    httpie_file(item).is_some_and(|path| {
                        names_secret_variant(path)
                            || path.split(';').next().is_some_and(names_secret_variant)
                    })
                })
                .map(|(_, item)| (*item).to_string())
        }
        _ => None,
    }
}
