//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the "reads inside scripts the agent executes" gap its header documents), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A script the line writes before it runs it (`[same-line-scripts]`). Each segment's writes are recorded as the scans
//! walk the line: the text a redirect (`>`, `>>`, `>|`, `&>`, `1>`) takes from echo, printf, a `cat` heredoc or what is
//! piped into `cat` or `tee` (`feeds::stdout_text`), what `tee` writes, and a copy (`cp`, `mv`, `ln`, `install`) of a
//! file the line wrote; `>>` appends. A run of the file is then judged by the scan that finds it, as a script: a
//! shell's file operand, `source` and `.`, `BASH_ENV` and `ENV`, `./FILE` run directly (an interpreter's `#!` makes it
//! a program), zsh's startup files under each `ZDOTDIR` the line sets and the shells' startup files under `~`, and an
//! interpreter's script file, read by `inline`'s literal rule. Anything else that writes a file, or names it (a
//! redirect of another command's output, a stderr redirect, `curl -o`, a program that names it, a copy of a file on
//! disk), leaves its text unreadable, and a run of it is held as `Unread::Written`. A file the line does not write is
//! read by neither guard (`[on-disk-scripts]`): reading it needs a hook file read the host does not grant.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use super::command::{Command, NON_READING, listed};
use super::feeds::{self, Input};
use super::grammar::{SHELL_INTERPRETERS, assignment};
use super::inline;
use super::names::last_segment;
use super::rereaders::{Rerun, Unread, hold};
use super::scan::Segments;
use super::shell::{Kind, Token};

/// The longest text a written file keeps; a longer one is unreadable.
const MAX_TEXT: usize = 256 * 1024;
/// The most readings a written file keeps (printf's per shell, times each append's); more are unreadable.
const MAX_VARIANTS: usize = 8;
/// The most `>>` appends to one file; more are unreadable, so that appending stays linear.
pub(super) const MAX_APPENDS: usize = 64;
/// The text the store hands out and copies across one scan of a line, as much as a command may hold; past it every
/// written file is unreadable, so a line that runs one file many times is read no longer than one that spells it out.
pub(super) const MAX_HANDED: usize = 1024 * 1024;
/// The most `ZDOTDIR` values a line sets; past them a zsh run is unreadable.
pub(super) const MAX_ZDOTDIRS: usize = 32;
/// zsh's startup files, read from `$ZDOTDIR`, else `~`.
const ZSH_STARTUP: [&str; 5] = [".zshenv", ".zprofile", ".zshrc", ".zlogin", ".zlogout"];
/// The startup files bash, sh, dash and ksh read from `~` (each shell's own: all are judged for any shell).
const HOME_STARTUP: [&str; 6] = [
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".bash_logout",
    ".profile",
    ".kshrc",
];
/// Commands that read or inspect a file and leave its text as it was: naming the file writes nothing.
const READERS: [&str; 26] = [
    "cat",
    "head",
    "tail",
    "less",
    "more",
    "grep",
    "egrep",
    "fgrep",
    "rg",
    "wc",
    "diff",
    "cmp",
    "od",
    "xxd",
    "hexdump",
    "strings",
    "nl",
    "md5sum",
    "md5",
    "shasum",
    "sha1sum",
    "sha256sum",
    "cksum",
    "bat",
    "source",
    ".",
];
/// The options that hand an interpreter its program in a word, or run a module: no operand is its script file.
const INLINE_OPTIONS: [&str; 6] = ["-c", "-e", "-E", "-r", "-p", "-m"];

/// What the line wrote to a file.
enum Written {
    /// The text, one per reading (printf prints per shell), and how many appends made it.
    Text(Vec<String>, usize),
    /// A write whose text the guard cannot read.
    Unread,
}

#[derive(Default)]
struct Store {
    /// Whether the line wrote or named a file, or set a `ZDOTDIR`: until then no run looks a file up.
    used: bool,
    files: HashMap<String, Written>,
    /// The last segment of each name a command that may write it names: a run of such a name is unreadable.
    named: HashSet<String>,
    /// Each `ZDOTDIR` the line sets, and whether it set more than `MAX_ZDOTDIRS`.
    zdotdirs: Vec<String>,
    zdotdirs_past: bool,
    /// Each startup file (`is_startup`) the line wrote or named, and whether it passed `MAX_ZDOTDIRS` of them: a shell
    /// run reads only these.
    startup: Vec<String>,
    startup_past: bool,
    /// The bytes of text handed out and copied (`MAX_HANDED`).
    handed: usize,
}

impl Store {
    /// Spends `texts`' bytes of the budget; false once it is spent.
    fn spend(&mut self, texts: &[String]) -> bool {
        self.handed += texts.iter().map(String::len).sum::<usize>();
        self.handed <= MAX_HANDED
    }

    fn text(&mut self, k: &str) -> Option<Option<Vec<String>>> {
        let Written::Text(texts, _) = self.files.get(k)? else {
            return Some(None);
        };
        // spent before the copy, so a run past the budget copies nothing
        self.handed += texts.iter().map(String::len).sum::<usize>();
        Some((self.handed <= MAX_HANDED).then(|| texts.clone()))
    }

    /// Notes `k` when it names a startup file.
    fn note_startup(&mut self, k: &str) {
        if is_startup(last_segment(k)) && !self.startup.iter().any(|s| s == k) {
            self.startup.push(k.to_string());
            if self.startup.len() > MAX_ZDOTDIRS {
                self.startup.clear();
                self.startup_past = true;
            }
        }
    }
}

/// Whether `name` is a startup file's name.
fn is_startup(name: &str) -> bool {
    name.starts_with('.') && (ZSH_STARTUP.contains(&name) || HOME_STARTUP.contains(&name))
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
}

/// Forgets the writes: a scan of a whole line starts here.
pub(super) fn reset() {
    STORE.with_borrow_mut(|s| *s = Store::default());
}

/// A path as the line names it, one way: `./`, `$PWD/` and empty or `.` components dropped, `$HOME/` as `~/`.
fn key(path: &str) -> String {
    if !path.contains('/') && !path.starts_with(['$', '~']) && path != "." {
        return path.to_string();
    }
    let path = ["$PWD/", "${PWD}/"]
        .iter()
        .find_map(|p| path.strip_prefix(p))
        .unwrap_or(path);
    let (root, rest) = match ["~/", "$HOME/", "${HOME}/"]
        .iter()
        .find_map(|p| path.strip_prefix(p))
    {
        Some(rest) => ("~/", rest),
        None if path == "~" || path == "$HOME" => ("~", ""),
        None => match path.strip_prefix('/') {
            Some(rest) => ("/", rest),
            None => ("", path),
        },
    };
    let parts: Vec<&str> = rest
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect();
    format!("{root}{}", parts.join("/"))
}

/// The text the line wrote to `path`, when it is readable; nothing is held.
pub(super) fn known(path: &str) -> Option<Vec<String>> {
    if !STORE.with_borrow(|s| s.used) {
        return None;
    }
    STORE.with_borrow_mut(|s| s.text(&key(path)).flatten())
}

/// The texts of the file a run of `path` reads, when the line wrote it: a write the guard cannot read, or a name a
/// writing command gave, holds the run as `Unread::Written`. Empty for a file the line does not write.
pub(super) fn texts(path: &str) -> Vec<String> {
    if !STORE.with_borrow(|s| s.used) {
        return Vec::new();
    }
    let k = key(path);
    let (texts, unread) = STORE.with_borrow_mut(|s| match s.text(&k) {
        Some(Some(t)) => (t, false),
        Some(None) => (Vec::new(), true),
        None => (Vec::new(), s.named.contains(last_segment(&k))),
    });
    if unread {
        hold(Unread::Written);
    }
    texts
}

/// Whether a written text is a program an interpreter's `#!` line runs (`#!/usr/bin/env python3`).
fn is_program(text: &str) -> bool {
    let Some(line) = text.strip_prefix("#!").and_then(|t| t.lines().next()) else {
        return false;
    };
    let mut words = line.split_whitespace();
    let Some(first) = words.next().map(last_segment) else {
        return false;
    };
    let named = if first == "env" {
        words.find(|w| !w.starts_with('-') && !w.contains('='))
    } else {
        Some(first)
    };
    named.is_some_and(|n| inline::is_interpreter(last_segment(n)))
}

/// The script file an interpreter runs: its first operand past the options, unless an option hands it the program
/// (`-c`, `-e`) or a module; deno's and bun's `run` is stepped over.
fn script_operand<'t>(base: &str, operands: &[&'t Token]) -> Option<&'t Token> {
    for o in operands {
        let t = o.text.as_str();
        if INLINE_OPTIONS.contains(&t) || t == "eval" {
            return None;
        }
        if t.starts_with('-') || (t == "run" && matches!(base, "deno" | "bun")) {
            continue;
        }
        return Some(o);
    }
    None
}

/// What `cmd` runs from a file the line wrote: the file its word names (`./s.sh`), an interpreter's script file, and
/// a shell's startup files. A text an interpreter runs is a `Program`, any other a `Script`.
pub(super) fn runs<'a>(cmd: &Command<'a>) -> Vec<Rerun<'a>> {
    let mut out = Vec::new();
    if !STORE.with_borrow(|s| s.used) {
        return out;
    }
    let base = &*cmd.base;
    if cmd.word.text.contains('/') {
        for t in texts(&cmd.word.text) {
            out.push(if is_program(&t) {
                Rerun::Program(t)
            } else {
                Rerun::Script(t)
            });
        }
    }
    if inline::is_interpreter(base)
        && let Some(file) = script_operand(base, &cmd.operands)
    {
        out.extend(texts(&file.text).into_iter().map(Rerun::Program));
    }
    if listed(&SHELL_INTERPRETERS, base) {
        out.extend(startup_runs(cmd));
    }
    out
}

/// The startup files a shell run reads that the line wrote: under `~` for any shell, and zsh's under each `ZDOTDIR`
/// the line or the command sets, else `~`.
fn startup_runs<'a>(cmd: &Command<'a>) -> Vec<Rerun<'a>> {
    let zsh = cmd.base == "zsh";
    let (files, past, zdotdirs) = STORE.with_borrow(|s| {
        let past = s.startup_past || (zsh && s.zdotdirs_past);
        let dirs = if zsh && !s.startup.is_empty() {
            s.zdotdirs.clone()
        } else {
            Vec::new()
        };
        (s.startup.clone(), past, dirs)
    });
    if past {
        hold(Unread::Written);
    }
    if files.is_empty() {
        return Vec::new();
    }
    let mut dirs: Vec<String> = zdotdirs.iter().map(|d| key(d)).collect();
    dirs.extend(
        cmd.assigns
            .iter()
            .filter_map(|w| zdotdir(&w.text))
            .map(|d| key(&d)),
    );
    dirs.push("~".into());
    let mut out = Vec::new();
    for f in files {
        let (dir, name) = f.rsplit_once('/').unwrap_or(("", &f));
        let read = (dir == "~" && HOME_STARTUP.contains(&name))
            || (zsh && ZSH_STARTUP.contains(&name) && dirs.iter().any(|d| d == dir));
        if read {
            out.extend(texts(&f).into_iter().map(Rerun::Script));
        }
    }
    out
}

fn zdotdir(word: &str) -> Option<String> {
    assignment(word)
        .filter(|(name, _)| *name == "ZDOTDIR")
        .map(|(_, v)| v.to_string())
}

/// Each reading of `old` followed by each of `add`, as `>>` appends; a text already holding the addition keeps it once
/// (each reading of a line records its writes again). Past `MAX_VARIANTS` or `MAX_TEXT`, unreadable.
fn appended(old: &[String], appends: usize, add: &[String]) -> Written {
    if appends >= MAX_APPENDS || old.len() * add.len() > MAX_VARIANTS {
        return Written::Unread;
    }
    let mut all: Vec<String> = Vec::new();
    for o in old {
        for a in add {
            let t = if o.contains(a.as_str()) {
                o.clone()
            } else {
                format!("{o}{a}")
            };
            if t.len() > MAX_TEXT {
                return Written::Unread;
            }
            if !all.contains(&t) {
                all.push(t);
            }
        }
    }
    Written::Text(all, appends + 1)
}

fn write(store: &mut Store, path: &str, text: Option<Vec<String>>, append: bool) {
    let k = key(path);
    let mut text =
        text.filter(|t| t.len() <= MAX_VARIANTS && t.iter().all(|x| x.len() <= MAX_TEXT));
    if let Some(t) = &mut text {
        t.dedup();
    }
    let text = text.filter(|t| store.spend(t));
    let new = match (append, store.files.get(&k), text) {
        (_, _, None) | (true, Some(Written::Unread), _) => Written::Unread,
        (true, Some(Written::Text(old, n)), Some(add)) => appended(old, *n, &add),
        (_, _, Some(t)) => Written::Text(t, usize::from(append)),
    };
    store.note_startup(&k);
    store.files.insert(k, new);
}

/// Records what segment `s` writes, after its scan: `words` are its command words, `cmd` the command they run.
pub(super) fn record(
    tokens: &[&Token],
    words: &[&Token],
    cmd: Option<&Command>,
    s: usize,
    segs: &Segments,
) {
    let writes = tokens
        .windows(2)
        .any(|w| is_write(w[0]) && w[1].kind == Kind::Word);
    let base = cmd.map_or("", |c| &*c.base);
    let zdots: Vec<String> = words.iter().filter_map(|w| zdotdir(&w.text)).collect();
    // a copy writes its destination below, from its sources' texts
    let copies = matches!(base.as_bytes(), b"cp" | b"mv" | b"ln" | b"install");
    let names = cmd.filter(|c| !c.operands.is_empty() && !copies && !leaves_files(c));
    if !writes && zdots.is_empty() && names.is_none() && !copies && base != "tee" {
        return;
    }
    // an interpreter's script file is run, not written
    let script = cmd.and_then(|c| {
        inline::is_interpreter(&c.base)
            .then(|| script_operand(&c.base, &c.operands))
            .flatten()
    });
    let here_strings = if writes || base == "tee" {
        feeds::fed_strings(tokens)
    } else {
        Vec::new()
    };
    let input = Input {
        heredocs: segs.heredocs_of(s),
        here_strings: &here_strings,
    };
    // what tee writes, read before the store is borrowed (a piped `cat` of a written file reads it)
    let tee_text = (base == "tee")
        .then(|| input.texts().or_else(|| feeds::piped_text(s, segs)))
        .flatten();
    STORE.with_borrow_mut(|store| {
        store.used = true;
        for d in zdots {
            if !store.zdotdirs.contains(&d) {
                store.zdotdirs.push(d);
            }
        }
        if store.zdotdirs.len() > MAX_ZDOTDIRS {
            store.zdotdirs.clear();
            store.zdotdirs_past = true;
        }
        // a name a writing command gives: its file's text is unknown
        if let Some(c) = names {
            for o in c
                .operands
                .iter()
                .filter(|o| !script.is_some_and(|f| std::ptr::eq(**o, f)))
            {
                for piece in o.text.split(ends_name).filter(|p| !p.is_empty()) {
                    let piece = piece.trim_start_matches('-');
                    let k = key(piece);
                    store.note_startup(&k);
                    store.named.insert(last_segment(&k).to_string());
                    store.files.insert(k, Written::Unread);
                }
            }
        }
        if let Some(c) = cmd {
            let ops: Vec<&str> = c
                .operands
                .iter()
                .map(|o| o.text.as_str())
                .filter(|t| !t.starts_with('-'))
                .collect();
            match base.as_bytes() {
                b"tee" => {
                    let append = c
                        .operands
                        .iter()
                        .any(|o| o.text == "-a" || o.text == "--append");
                    for f in ops {
                        write(store, f, tee_text.clone(), append);
                    }
                }
                b"cp" | b"mv" | b"ln" | b"install" if ops.len() >= 2 => {
                    let (dest, sources) = ops.split_last().unwrap_or((&"", &[]));
                    for src in sources {
                        let text = store.text(&key(src)).flatten();
                        write(store, dest, text.clone(), false);
                        write(store, &format!("{dest}/{}", last_segment(src)), text, false);
                    }
                }
                _ => {}
            }
        }
    });
    if !writes {
        return;
    }
    // the redirects: what the command prints, to stdout; anything else written there is unknown
    let mut printed = None;
    for w in tokens.windows(2) {
        let (op, target) = (w[0], w[1]);
        if !is_write(op) || target.kind != Kind::Word {
            continue;
        }
        let fd = op.text.trim_end_matches(['>', '|']);
        let text = if matches!(fd, "" | "1" | "&") {
            printed
                .get_or_insert_with(|| feeds::stdout_text(words, input, s, segs))
                .clone()
        } else {
            None
        };
        STORE.with_borrow_mut(|store| write(store, &target.text, text, op.text.ends_with(">>")));
    }
}

/// A redirect that writes a file: not a read, a here-string, a duplication or a process substitution.
fn is_write(op: &Token) -> bool {
    op.kind == Kind::Op && !op.dup && !op.read && !op.text.ends_with("<<<") && op.text.contains('>')
}

/// The characters that end a file name inside a word a command is given (`--output=s.sh`, `print > "s.sh"`).
fn ends_name(c: char) -> bool {
    c.is_whitespace() || u8::try_from(c).is_ok_and(|b| b"'\"`()[]{}<>,;=+|&!*?$@#%^:".contains(&b))
}

/// Whether `cmd` leaves the files it names as they were, or runs one (a shell, `source`): naming a file there writes
/// nothing.
fn leaves_files(cmd: &Command) -> bool {
    let base = &*cmd.base;
    listed(&SHELL_INTERPRETERS, base) || listed(&NON_READING, base) || listed(&READERS, base)
}
