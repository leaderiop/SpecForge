//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`findSecretRead`, `findDebuggerCliSpawn` and the scans they call), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! One walk of a shell line finds both of the guard's verdicts: which operand of which command reads a secret file,
//! and the spawn of the debugger as a CLI process. Each script is tokenized once and each command resolved once, and
//! every command another one runs (`eval`, `sh -c`, `source <(…)`, a shell's input, a `${…}` default, a brace list, a
//! pager or a git setting, `xargs`, `find -exec`, `watch`) is walked for both, so the two cannot read one command
//! differently. Upstream runs a secret scan and then a spawn scan that reads fewer places
//! (`[debugger-reads-rereaders]`). A nested script is walked three levels deep, and a deeper one is held as too nested
//! (gsd-core v1.24.0 #6136); a command another program starts is judged as the command it is, on its launcher's input
//! (`rereaders`, gsd-core v1.24.0 #6114). The command a segment's words run is found past its wrappers by `command`.

use super::ansi_c;
use super::command::{Command, NON_READING, listed, resolve};
use super::debugger;
use super::feeds::{self, Input};
use super::git::{name_only, scan_git_config};
use super::inline;
use super::names::{expand_operand_word, names_secret_operand};
use super::params;
use super::programs;
use super::rereaders::{Rerun, Unread, hold, reruns, too_deep};
use super::shell::{Kind, Token, stopped, tokenize};
use super::startup;
use super::written;
use super::zsh_math;

/// What a walk of a command finds: the first secret file it reads, and the first debugger it launches while it looks
/// for one. A read ends the walk, since it is the denial whatever else the command runs; a launch does not, since a
/// read later in the line outranks it, as upstream's `scanBashReadings` ranks the secret scan first.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub read: Option<String>,
    pub spawn: Option<String>,
    /// Whether the walk looks for a launch: a reading the launch is not judged under reads for the secret alone.
    spawns: bool,
}

impl Found {
    pub(super) fn new(spawns: bool) -> Self {
        Self {
            spawns,
            ..Self::default()
        }
    }

    /// Whether a read was found: nothing more needs walking.
    pub(super) fn done(&self) -> bool {
        self.read.is_some()
    }

    /// Whether the walk still looks for a launch.
    pub(super) fn seeks_spawn(&self) -> bool {
        self.spawns && self.spawn.is_none()
    }

    /// Notes `hit` as the read, unless one is noted; whether there is one now.
    pub(super) fn read(&mut self, hit: Option<String>) -> bool {
        if self.read.is_none() {
            self.read = hit;
        }
        self.done()
    }

    /// Notes `hit` as the launch while the walk looks for one.
    pub(super) fn launch(&mut self, hit: Option<String>) {
        if self.seeks_spawn() {
            self.spawn = hit;
        }
    }

    /// Adds what a walk inside this one found; whether there is a read now.
    pub(super) fn add(&mut self, inner: Found) -> bool {
        self.launch(inner.spawn);
        self.read(inner.read)
    }

    /// Walks a script `depth` scripts deep (a nested span's, a variable's, a git setting's), for the launch too while
    /// this walk looks for one; whether it reads.
    pub(super) fn script(&mut self, script: &str, depth: usize) -> bool {
        let inner = walk(script, depth, self.seeks_spawn());
        self.add(inner)
    }

    /// Notes the read of the file a value names (`operand_secret`); a file launches no debugger.
    pub(super) fn file(&mut self, value: &str) -> bool {
        self.read(operand_secret(value))
    }
}

/// Whether an operand names a secret file: `@file`, `--opt=file`, and in a single-dash word (`-2if.env`) both the
/// two-character strip and the value after the run of option characters (`-if.env`, `-nf=.env`; #5046). At most
/// three name checks, whatever the word's length. The run also swallows a value's leading letters and digits, so
/// `-fapp.env` is denied although `cat app.env` is not: upstream's fail-safe false positive, pinned in the tests.
pub(super) fn operand_names_secret(text: &str) -> bool {
    let v = text.strip_prefix('@').unwrap_or(text);
    if v.starts_with("--") {
        return names_secret_operand(v.split_once('=').map_or(v, |(_, value)| value));
    }
    let mut cs = v.chars();
    let (Some('-'), Some(second), Some(_)) = (cs.next(), cs.next(), cs.next()) else {
        return names_secret_operand(v);
    };
    if second == '-' {
        return names_secret_operand(v);
    }
    if names_secret_operand(&v[1 + second.len_utf8()..]) {
        return true;
    }
    // An ASCII run, so `end` is a char boundary.
    let end = 1 + v[1..].bytes().take_while(u8::is_ascii_alphanumeric).count();
    if end > 2 && names_secret_operand(&v[end..]) {
        return true;
    }
    v.as_bytes().get(end) == Some(&b'=') && names_secret_operand(&v[end + 1..])
}

/// The segments of a line, for the scans that look at the command before a pipe. Each segment's tokens are a run of
/// one list ordered by segment, cut at `starts`; a segment's number counts the separators before it, so there are no
/// more segments than the line has tokens.
pub(super) struct Segments<'a> {
    /// The words and redirection operators, by segment: segment `s`'s are `tokens[starts[s]..starts[s + 1]]`.
    tokens: Vec<&'a Token>,
    starts: Vec<usize>,
    /// The heredoc bodies, cut the same way.
    heredocs: Vec<&'a Token>,
    heredoc_starts: Vec<usize>,
    sep_after: Vec<Option<&'a str>>,
}

/// `tokens` in segment order, each segment's in line order, and where each segment's run starts (`last + 2` offsets).
fn by_segment<'a>(
    tokens: impl Iterator<Item = &'a Token>,
    last: usize,
) -> (Vec<&'a Token>, Vec<usize>) {
    let mut list: Vec<&Token> = tokens.collect();
    // stable, and linear on a line already in order
    list.sort_by_key(|t| t.seg);
    let mut starts = vec![0; last + 2];
    for t in &list {
        starts[t.seg + 1] += 1;
    }
    for s in 1..starts.len() {
        starts[s] += starts[s - 1];
    }
    (list, starts)
}

impl<'a> Segments<'a> {
    /// A line's tokens by segment, and the number of its last segment.
    pub(super) fn of(tokens: &'a [Token]) -> (Self, usize) {
        let last = tokens.iter().map(|t| t.seg).max().unwrap_or(0);
        let mut sep_after = vec![None; last + 1];
        for t in tokens.iter().filter(|t| t.kind == Kind::Sep) {
            sep_after[t.seg] = Some(t.text.as_str());
        }
        let own = tokens
            .iter()
            .filter(|t| !matches!(t.kind, Kind::Sep | Kind::Heredoc));
        let (list, starts) = by_segment(own, last);
        let bodies = tokens.iter().filter(|t| t.kind == Kind::Heredoc);
        let (heredocs, heredoc_starts) = by_segment(bodies, last);
        let segs = Segments {
            tokens: list,
            starts,
            heredocs,
            heredoc_starts,
            sep_after,
        };
        (segs, last)
    }

    /// `(operator, previous segment)` before segment `s`: the last non-grouping separator, and the nearest earlier
    /// segment that holds a word.
    pub(super) fn preceding(&self, s: usize) -> (Option<&str>, Option<usize>) {
        let Some(prev) = (0..s)
            .rev()
            .find(|&p| self.tokens_of(p).iter().any(|t| t.kind == Kind::Word))
        else {
            return (None, None);
        };
        let op = self
            .sep_after
            .get(prev..s)
            .unwrap_or_default()
            .iter()
            .flatten()
            .copied()
            .rfind(|t| !matches!(t.as_bytes(), b"(" | b")" | b"{" | b"}"));
        (op, Some(prev))
    }

    /// The tokens of segment `seg` but its heredoc bodies: words and redirection operators.
    pub(super) fn tokens_of(&self, seg: usize) -> &[&Token] {
        run(&self.tokens, &self.starts, seg)
    }

    /// The heredoc bodies segment `seg` opens.
    pub(super) fn heredocs_of(&self, seg: usize) -> &[&Token] {
        run(&self.heredocs, &self.heredoc_starts, seg)
    }

    pub(super) fn words_of(&self, seg: usize) -> Vec<&Token> {
        self.tokens_of(seg)
            .iter()
            .copied()
            .filter(|t| t.kind == Kind::Word)
            .collect()
    }
}

/// Segment `seg`'s run of `list`, cut at `starts`; empty past the last segment.
fn run<'l, 'a>(list: &'l [&'a Token], starts: &[usize], seg: usize) -> &'l [&'a Token] {
    match (starts.get(seg), starts.get(seg + 1)) {
        (Some(&a), Some(&b)) => &list[a..b],
        _ => &[],
    }
}

/// Walks `command`, `depth` scripts deep, as it is written, under each reading of its dollar-quoting when it holds some
/// (`ansi_c::each_shell`): for its read and, when `spawns`, its launch. The readers' character budget is charged once
/// per verdict the walk judges (`zsh_math::per_verdict`).
pub(super) fn walk(command: &str, depth: usize, spawns: bool) -> Found {
    let mut found = Found::new(spawns);
    if stopped() || too_deep(command, depth) {
        return found;
    }
    zsh_math::per_verdict(1 + usize::from(spawns), || {
        ansi_c::each_shell(command, || {
            // the line's writes are forgotten when it is the whole line (`written`)
            if depth == 0 {
                written::reset();
            }
            scan_command(command, depth, &mut found);
            found.done().then_some(())
        })
    });
    found
}

/// One reading of `walk`.
fn scan_command(command: &str, depth: usize, found: &mut Found) {
    let (tokens, nested) = tokenize(command);
    if stopped() {
        return;
    }
    for sub in &nested {
        if found.script(sub, depth + 1) {
            return;
        }
    }
    let (segs, max_seg) = Segments::of(&tokens);
    let mut words = Vec::new();
    for s in 0..=max_seg {
        if stopped() {
            return;
        }
        let seg_tokens = segs.tokens_of(s);
        if seg_tokens.is_empty() {
            continue;
        }
        words.clear();
        let mut here_strings = Vec::new();
        let mut k = 0;
        while k < seg_tokens.len() {
            let t = seg_tokens[k];
            k += 1;
            if t.kind != Kind::Op {
                words.push(t);
            } else if !t.dup
                && let Some(target) = seg_tokens.get(k).filter(|n| n.kind == Kind::Word)
            {
                k += 1;
                let fed = target
                    .procsub
                    .as_deref()
                    .filter(|_| matches!(t.text.as_str(), "<" | "0<"))
                    .and_then(feeds::procsub_printed);
                let read = if t.text.ends_with("<<<") {
                    here_strings.push(target.text.to_string());
                    None
                } else if let Some(texts) = fed.or_else(|| {
                    // a `<` from a file the line wrote feeds its text (`written`)
                    matches!(t.text.as_str(), "<" | "0<")
                        .then(|| written::known(&target.text))
                        .flatten()
                }) {
                    // a `<` from a process substitution feeds stdin what it prints, as a here-string does
                    here_strings.extend(texts);
                    None
                } else if t.read
                    && (names_secret_operand(&target.text)
                        || params::matching(&target.text, names_secret_operand).is_some())
                {
                    // the denial names the word as written, as upstream's does (#6132)
                    Some(target.text.to_string())
                } else if t.read {
                    braced(target).into_iter().find(|w| names_secret_operand(w))
                } else {
                    None
                };
                if found.read(read) {
                    return;
                }
            }
        }
        // a word that sets a variable a shell or git reads as a file, or runs, wherever it stands (`startup`)
        if words
            .iter()
            .any(|w| startup::assigned_read(w, depth, found))
        {
            return;
        }
        let mut split = Vec::new();
        let Some(cmd) = resolve(&words, &mut split) else {
            written::record(seg_tokens, &words, None, s, &segs);
            continue;
        };
        if cmd
            .assigns
            .iter()
            .any(|w| startup::assigned_read(w, depth, found))
        {
            return;
        }
        let input = Input {
            heredocs: segs.heredocs_of(s),
            here_strings: &here_strings,
        };
        if judge_command(&cmd, input, s, &segs, depth, 0, found)
            || judge_word_defaults(&cmd, input, s, &segs, depth, found)
            || judge_word_braces(&cmd, input, s, &segs, depth, found)
        {
            return;
        }
        written::record(seg_tokens, &words, Some(&cmd), s, &segs);
    }
}

/// What `cmd` runs when its command word's `${…}` defaults expand (#6132): `${x:-cat} .env` runs cat, and
/// `${x:-/bin/sh -c 'cat .env'}` a shell, so each variant is split into the words it holds, put before the operands,
/// and judged as the command it makes. Whether it reads.
fn judge_word_defaults(
    cmd: &Command,
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
    found: &mut Found,
) -> bool {
    let found = std::cell::RefCell::new(found);
    params::matching(&cmd.word.text, |variant| {
        let (tokens, _) = tokenize(variant);
        let mut words: Vec<&Token> = tokens.iter().filter(|t| t.kind == Kind::Word).collect();
        words.extend(cmd.operands.iter().copied());
        let found = &mut **found.borrow_mut();
        resolve(&words, &mut Vec::new())
            .is_some_and(|started| judge_command(&started, input, s, segs, depth, 0, found))
    });
    found.into_inner().done()
}

/// What `cmd` runs when its command word brace-expands to more than one word (`{cat,.env}` runs `cat .env`): the words
/// are put before the operands and judged as the command they make. Whether it reads.
fn judge_word_braces(
    cmd: &Command,
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
    found: &mut Found,
) -> bool {
    let words = braced(cmd.word);
    if words.len() < 2 {
        return false;
    }
    let made: Vec<Token> = words
        .into_iter()
        .map(|w| Token::split_word(w, cmd.word.seg, cmd.word.split))
        .collect();
    let mut all: Vec<&Token> = made.iter().collect();
    all.extend(cmd.operands.iter().copied());
    resolve(&all, &mut Vec::new())
        .is_some_and(|started| judge_command(&started, input, s, segs, depth, 0, found))
}

/// The words `word` brace-expands to, when it holds an unquoted `{` (`Token::braces`): bash and zsh expand `{a,b}` and
/// `{a..z}` before the command runs (`[operand-brace-expansion]`). Empty for any other word, and for one past what the
/// expander reads, which holds the command as too complex.
pub(super) fn braced(word: &Token) -> Vec<String> {
    if !word.braces {
        return Vec::new();
    }
    expand_operand_word(&word.text).unwrap_or_else(|| {
        hold(Unread::Braces);
        Vec::new()
    })
}

/// The word, or the variant of its `${…}` defaults (#6132), by which an operand names a secret file.
pub(super) fn operand_secret(text: &str) -> Option<String> {
    if operand_names_secret(text) {
        return Some(text.to_string());
    }
    params::matching(text, operand_names_secret)
}

/// What `cmd`, the command of segment `s`, reads and launches: what it runs again (`rereaders`), its script and names,
/// an operand, an interpreter's program, and the `--agent` of `claude`. `launches` counts the commands that started it
/// (a find action's `find`); a started command runs on its launcher's input (`find . -exec sh \; <<EOF`). Whether it
/// reads.
fn judge_command(
    cmd: &Command,
    input: Input,
    s: usize,
    segs: &Segments,
    depth: usize,
    launches: usize,
    found: &mut Found,
) -> bool {
    let operands = &cmd.operands;
    let base = &*cmd.base;
    for run in reruns(cmd, launches) {
        let read = match run {
            Rerun::Script(script) => params::walk_with_defaults(&script, depth + 1, found),
            Rerun::Program(text) => {
                if found.seeks_spawn() {
                    found.launch(inline::named_spawn(&text));
                }
                found.read(inline::named_read(&text))
            }
            Rerun::ShellInput(operands) => feeds::shell_input_texts(&operands, input, s, segs)
                .iter()
                .any(|src| params::walk_with_defaults(src, depth + 1, found)),
            Rerun::Command(words) => resolve(&words, &mut Vec::new()).is_some_and(|started| {
                judge_command(&started, input, s, segs, depth, launches + 1, found)
            }),
        };
        if read {
            return true;
        }
    }
    if base == "source" || base == "." {
        for w in operands {
            let file = !feeds::is_stdin_path(&w.text) && w.procsub.is_none();
            if (file && found.file(&w.text))
                || feeds::sourced_texts(w, input, s, segs)
                    .iter()
                    .any(|src| params::walk_with_defaults(src, depth + 1, found))
            {
                return true;
            }
        }
        return false;
    }
    if base == "eval" {
        return false;
    }
    let read = match base.as_bytes() {
        b"xargs" => feeds::xargs_input(operands, input, s, segs, depth, found),
        b"git" | b"git.exe" => scan_git_config(operands, &cmd.assigns, depth, found),
        _ => false,
    };
    if read || found.read(feeds::request_item(cmd)) {
        return true;
    }
    // a file a sed script or an awk program reads (`programs`)
    let program_read = programs::program(base, operands).and_then(|p| {
        p.effects
            .reads
            .into_iter()
            .find(|r| names_secret_operand(r))
    });
    if found.read(program_read) {
        return true;
    }
    // an interpreter's inline or piped program (`inline`): the debugger it starts, and the file it names after the
    // operand upstream reads whole
    let programs: Vec<String> = if inline::is_interpreter(base) {
        operands
            .iter()
            .map(|o| o.text.to_string())
            .chain(feeds::input_texts(input, s, segs))
            .collect()
    } else {
        Vec::new()
    };
    if found.seeks_spawn() {
        found.launch(programs.iter().find_map(|text| inline::named_spawn(text)));
    }
    if found.seeks_spawn() && (base == "claude" || base == "claude.exe") {
        found.launch(debugger::launched(operands));
    }
    if listed(&NON_READING, base) {
        return false;
    }
    let exempt = name_only(base, operands);
    let operand = operands.iter().enumerate().find_map(|(k, o)| {
        // a name's first expansion is the name; any word its braces add after it is an operand (`grep {x,.env} f`)
        let name = exempt.contains(&k);
        (!name)
            .then(|| operand_secret(&o.text))
            .flatten()
            .or_else(|| {
                braced(o)
                    .iter()
                    .skip(usize::from(name))
                    .find_map(|w| operand_secret(w))
            })
    });
    found.read(operand.or_else(|| programs.iter().find_map(|text| inline::named_read(text))))
}
