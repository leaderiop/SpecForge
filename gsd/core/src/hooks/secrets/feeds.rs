//! Ported from gsd-core v1.19.0 hooks/gsd-secret-read-guard.js (`reconstructedScript`, `reconstructedProcsub`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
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
//! (`requestItemSecretRead`, `ghFieldOption`, `GH_VALUE_SHORT_FLAGS`, `HTTPIE_FILE_ITEM_RE`, `skipShellKeywords`): the
//! file a gh api `-F` field or an httpie item names after an `@` is opened and sent.

use super::names::{last_segment, names_secret};
use super::rereaders::{SHELL_INTERPRETERS, is_dash_c, xargs_sub};
use super::scan::{
    Command, NON_READING, Segments, find_secret_read, operand_names_secret, resolve,
};
use super::shell::{Kind, Token, tokenize};

/// What a segment feeds its command on stdin besides a pipe: its heredoc bodies and here-strings.
#[derive(Clone, Copy, Default)]
pub(super) struct Input<'a> {
    pub heredocs: &'a [&'a Token],
    pub here_strings: &'a [String],
}

impl Input<'_> {
    /// The text the feeds hand stdin, bodies then strings joined by a newline, or none when nothing is fed.
    fn text(self) -> Option<String> {
        let parts: Vec<&str> = self
            .heredocs
            .iter()
            .map(|h| h.text.as_str())
            .chain(self.here_strings.iter().map(String::as_str))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }
}

/// The words of a segment's command: a redirection's target (`<<< text`, `> file`) is not an operand.
pub(super) fn command_words<'a>(tokens: &[&'a Token]) -> Vec<&'a Token> {
    let mut words = Vec::new();
    let mut k = 0;
    while let Some(&t) = tokens.get(k) {
        k += 1;
        if t.kind == Kind::Op {
            k += usize::from(!t.dup && tokens.get(k).is_some_and(|n| n.kind == Kind::Word));
        } else if t.kind == Kind::Word {
            words.push(t);
        }
    }
    words
}

/// The here-string targets of a segment's tokens: the word after each `<<<`.
pub(super) fn here_string_targets(tokens: &[&Token]) -> Vec<String> {
    tokens
        .windows(2)
        .filter(|w| w[0].kind == Kind::Op && !w[0].dup && w[0].text.ends_with("<<<"))
        .filter(|w| w[1].kind == Kind::Word)
        .map(|w| w[1].text.clone())
        .collect()
}

/// What a bare `cat` prints: its stdin, fed by a heredoc or here-string, unless a file operand other than `-` means
/// it reads no stdin.
fn cat_printed(cmd: &Command, input: Input) -> Option<String> {
    let mut named = cmd
        .operands
        .iter()
        .filter(|w| !w.text.starts_with('-') || w.text == "-")
        .peekable();
    if named.peek().is_some() && !named.any(|w| w.text == "-") {
        return None;
    }
    input.text()
}

/// The text `words` print, which a shell may read from a pipe or a process substitution: echo's and printf's
/// operands, and what a bare `cat` or a `tee` prints from the heredoc or here-string fed to it. Any other source
/// (`cat gen.sh`, `curl …`) is not knowable.
pub(super) fn printed(words: &[&Token], input: Input) -> Option<String> {
    let cmd = resolve(words)?;
    let join = |ops: &[&Token]| {
        ops.iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    match cmd.base.as_str() {
        "cat" => cat_printed(&cmd, input),
        // tee prints its stdin; the files it names are outputs
        "tee" => input.text(),
        "echo" => {
            let skip = cmd
                .operands
                .iter()
                .take_while(|w| {
                    w.text.len() > 1
                        && w.text.starts_with('-')
                        && w.text[1..].chars().all(|c| "neE".contains(c))
                })
                .count();
            Some(join(&cmd.operands[skip..]))
        }
        "printf" => Some(join(&cmd.operands)),
        _ => None,
    }
}

/// What the first command of a process substitution (`<(…)`) prints, with the heredocs and here-strings it opens.
pub(super) fn procsub_printed(inner: &str) -> Option<String> {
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

/// The text piped into segment `s`, when it is knowable: what the nearest segment before the pipe prints, read
/// through a `tee` or a bare `cat` that only passes on the text piped into it. Each step goes to an earlier segment.
pub(super) fn piped_text(s: usize, segs: &Segments) -> Option<String> {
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
        let cmd = resolve(&words)?;
        let passes_on = input.text().is_none()
            && (cmd.base == "tee"
                || cmd.base == "cat" && cmd.operands.iter().all(|w| w.text.starts_with('-')));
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

/// xargs's replace string among its options before the sub-command at `sub`: `-I STR`, `-ISTR`, `-i[STR]`,
/// `--replace[=STR]` (`{}` by default), or none.
fn xargs_replace_str(operands: &[&Token], sub: usize) -> Option<String> {
    for (i, word) in operands[..sub].iter().enumerate() {
        let t = word.text.as_str();
        if t == "-I" {
            return operands.get(i + 1).map(|v| v.text.clone());
        }
        if t == "-i" || t == "--replace" {
            return Some("{}".into());
        }
        if let Some(r) = t.strip_prefix("--replace=") {
            return Some(if r.is_empty() { "{}" } else { r }.into());
        }
        if let Some(r) = t
            .strip_prefix("-I")
            .or_else(|| t.strip_prefix("-i"))
            .filter(|r| !r.is_empty())
        {
            return Some(r.into());
        }
    }
    None
}

/// `… | xargs [-I STR] SHELL -c [SCRIPT]`: each word xargs reads, as it hands it on, is the script (no script, or
/// the script is the replace string), or takes the replace string's place in it.
fn xargs_shell_scripts(
    shell_operands: &[&Token],
    replace: Option<&str>,
    words: &[String],
    depth: usize,
) -> Option<String> {
    let c = shell_operands.iter().position(|w| is_dash_c(&w.text))?;
    let script = shell_operands.get(c + 1).map(|w| w.text.as_str());
    words.iter().find_map(|w| {
        let word = xargs_unquoted(w);
        let text = match (script, replace) {
            (None, _) => word,
            (Some(s), Some(r)) if s == r => word,
            (Some(s), Some(r)) if !r.is_empty() && s.contains(r) => s.replace(r, &word),
            _ => return None,
        };
        find_secret_read(&text, depth + 1)
    })
}

/// `text` split on whitespace outside a `${…}`, whose subscript or default may hold a space.
fn split_outside_params(text: &str) -> Vec<String> {
    let (mut fields, mut current) = (Vec::new(), String::new());
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '$' && text[i + 1..].starts_with('{') {
            let end = param_close(text, i + 2).map_or(text.len(), |e| e + 1);
            current += &text[i..end];
            while chars.peek().is_some_and(|&(j, _)| j < end) {
                chars.next();
            }
        } else if c.is_whitespace() {
            if !current.is_empty() {
                fields.push(std::mem::take(&mut current));
            }
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        fields.push(current);
    }
    fields
}

/// The byte index of the `}` closing the `${` whose text starts at `i`: quotes, `$'…'` and nested `${` are read.
fn param_close(text: &str, mut i: usize) -> Option<usize> {
    let b = text.as_bytes();
    let mut depth = 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'\'' => i += text[i + 1..].find('\'')? + 1,
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'$' if b.get(i + 1) == Some(&b'\'') => {
                i += 2;
                while *b.get(i)? != b'\'' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'$' if b.get(i + 1) == Some(&b'{') => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The names xargs reads on stdin, judged as its sub-command's operands: the words of a here-string or heredoc fed
/// to it, else of the command piped into it (`find … | xargs cat`); a shell sub-command runs each word, or its
/// script with the word in place of the replace string (#6114, #6433). Read only where stdin holds the names: `-a
/// FILE` replaces it, and a sub-command that reads nothing as written (`xargs ls`, not `xargs sudo ls`) reads none.
pub(super) fn xargs_input(
    operands: &[&Token],
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
) -> Option<String> {
    let (sub, arg_file) = xargs_sub(operands);
    let sub = sub?;
    if arg_file || NON_READING.contains(&last_segment(&operands[sub].text).to_lowercase().as_str())
    {
        return None;
    }
    let started = resolve(&operands[sub..]);
    let shell = started
        .as_ref()
        .filter(|c| SHELL_INTERPRETERS.contains(&c.base.as_str()));
    let replace = xargs_replace_str(operands, sub);
    let judge = |words: &[String]| {
        shell
            .and_then(|sh| xargs_shell_scripts(&sh.operands, replace.as_deref(), words, depth))
            .or_else(|| {
                words
                    .iter()
                    .find(|w| operand_names_secret(w) || operand_names_secret(&xargs_unquoted(w)))
                    .cloned()
            })
    };
    let fed: Vec<String> = input
        .here_strings
        .iter()
        .map(String::as_str)
        .chain(input.heredocs.iter().map(|h| h.text.as_str()))
        .flat_map(split_outside_params)
        .collect();
    if let Some(hit) = judge(&fed) {
        return Some(hit);
    }
    let (op, prev) = segs.preceding(s);
    if !matches!(op, Some("|" | "|&")) {
        return None;
    }
    let piped = resolve(&segs.words_of(prev?))?;
    judge(
        &piped
            .operands
            .iter()
            .map(|w| w.text.clone())
            .collect::<Vec<_>>(),
    )
}

/// gh api's short options that take a value: in a cluster the rest of the word is that option's value.
const GH_VALUE_SHORT: &str = "HXqtpf";
/// The words the shell reads as a keyword before a command (`do gh api …`, `! http …`).
const SHELL_KEYWORDS: [&str; 8] = ["do", "then", "else", "elif", "!", "while", "until", "if"];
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
    let past_keyword;
    let cmd = if SHELL_KEYWORDS.contains(&cmd.base.as_str()) {
        // a keyword stands only where a command starts, so every keyword is before any wrapper
        let k = cmd
            .operands
            .iter()
            .take_while(|w| SHELL_KEYWORDS.contains(&w.text.as_str()))
            .count();
        past_keyword = resolve(&cmd.operands[k..])?;
        &past_keyword
    } else {
        cmd
    };
    let ops = &cmd.operands;
    match cmd.base.strip_suffix(".exe").unwrap_or(&cmd.base) {
        "gh" if ops.first().is_some_and(|w| w.text == "api") => {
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
                names_secret(path).then(|| text.to_string())
            })
        }
        "http" | "https" => {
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
                        names_secret(path) || path.split(';').next().is_some_and(names_secret)
                    })
                })
                .map(|(_, item)| (*item).to_string())
        }
        _ => None,
    }
}
