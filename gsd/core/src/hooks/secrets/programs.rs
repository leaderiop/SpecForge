//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the search-operand carve-out of `findSecretRead`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The program a command reads as text, beside its operands: a sed script and an awk program. Upstream judges such
//! a word as a path; here it is read as the program it is (`[program-operands]`). The program is a name (`sed
//! 's/\.env/x/' f` and `awk '/\.env/' f` read `f` only, as a search pattern is a name, #5884), and what it does is
//! judged: a file it reads (sed's `r` and `R`, awk's `getline <`, an `ARGV` assignment, gawk's `@include`) is a read, a
//! command it runs (sed's `e COMMAND`, awk's pipes and `system`) goes through the shell reader, and a command or file
//! the program computes as it runs (sed's `e` alone and the `s///e` flag, which run the input; an awk variable in one
//! of those places; a gawk extension) cannot be read, so the command is denied as `program-too-complex`. A `-f`
//! script file and every file operand stay reads.

mod awk;
mod sed;

use super::rereaders::{Unread, hold};
use super::shell::Token;
use awk::Brackets;
use sed::Dialect;

/// What a program does besides being a name.
#[derive(Default)]
pub(super) struct Effects {
    /// The files it reads, as written.
    pub reads: Vec<String>,
    /// The shell commands it runs.
    pub runs: Vec<String>,
    /// Whether it runs a command or reads a file whose name or text it computes as it runs.
    pub computed: bool,
}

impl Effects {
    fn add(&mut self, other: Effects) {
        self.reads.extend(other.reads);
        self.runs.extend(other.runs);
        self.computed |= other.computed;
    }
}

/// The program operands of a command: the operands that are only names, and what the programs do.
#[derive(Default)]
pub(super) struct Program {
    pub names: Vec<usize>,
    pub effects: Effects,
}

/// The program of `base`'s operands, for a command that reads one; a program that computes what it runs is held as
/// too complex (`Unread::Program`).
pub(super) fn program(base: &str, operands: &[&Token]) -> Option<Program> {
    let p = match base.as_bytes() {
        b"sed" | b"gsed" => sed_program(operands),
        b"awk" | b"gawk" | b"mawk" | b"nawk" => awk_program(operands),
        _ => return None,
    };
    if p.effects.computed {
        hold(Unread::Program);
    }
    Some(p)
}

/// What a word of a sed command is under one reading of its options, with the byte where its value starts (an
/// attached value: `-es/x/y/`).
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Script(usize),
    File(usize),
    /// An option's value that names nothing sed opens: an `-i` suffix, a `-l` length.
    Value,
}

/// A sed's reading of its options: BSD's (getopt, stopping at the first operand; a bare `-i` takes the next word),
/// GNU's (getopt_long, which permutes, so an option may follow an operand) and GNU's under `POSIXLY_CORRECT` (no
/// permuting).
#[derive(Clone, Copy, PartialEq)]
enum Reading {
    Bsd,
    Gnu,
    GnuPosix,
}

/// What a value-taking option's value is.
type Taker = fn(usize) -> Role;

/// GNU sed's long options, each with the role of its value: none, one it requires (the next word or after `=`), or
/// one it takes only after `=` (`--in-place=SUF`). getopt_long takes any unambiguous prefix (`--expr`).
const GNU_SED_LONG: [(&str, Option<Taker>, bool); 18] = [
    ("binary", None, false),
    ("debug", None, false),
    ("expression", Some(Role::Script), true),
    ("file", Some(Role::File), true),
    ("follow-symlinks", None, false),
    ("help", None, false),
    ("in-place", Some(|_| Role::Value), false),
    ("line-length", Some(|_| Role::Value), true),
    ("null-data", None, false),
    ("zero-terminated", None, false),
    ("posix", None, false),
    ("quiet", None, false),
    ("silent", None, false),
    ("regexp-extended", None, false),
    ("sandbox", None, false),
    ("separate", None, false),
    ("unbuffered", None, false),
    ("version", None, false),
];

/// The long option `name` names, or the one it is the only prefix of.
fn long_option<T: Copy>(
    table: &[(&'static str, T, bool)],
    name: &str,
) -> Option<(&'static str, T, bool)> {
    if let Some(&found) = table.iter().find(|o| o.0 == name) {
        return Some(found);
    }
    let mut prefixed = table
        .iter()
        .filter(|o| !name.is_empty() && o.0.starts_with(name));
    match (prefixed.next(), prefixed.next()) {
        (Some(&found), None) => Some(found),
        _ => None,
    }
}

/// Each word's role under one reading of sed's options; none when that sed refuses its options, so it runs nothing.
fn sed_roles(operands: &[&Token], reading: Reading) -> Option<Vec<Option<Role>>> {
    let n = operands.len();
    let mut roles = vec![None; n];
    let mut scripted = false;
    let mut positional = Vec::new();
    let mut end_of_options = false;
    let mut k = 0;
    while k < n {
        let t = operands[k].text.as_str();
        if end_of_options || !t.starts_with('-') || t == "-" {
            positional.push(k);
            k += 1;
            end_of_options |= reading != Reading::Gnu;
            continue;
        }
        // the role of the value an option takes, and where it starts in this word when it is attached
        let mut value: Option<(Taker, Option<usize>)> = None;
        if t == "--" {
            end_of_options = true;
        } else if let Some(long) = t.strip_prefix("--") {
            if reading == Reading::Bsd {
                return None;
            }
            let (name, attached) = long
                .split_once('=')
                .map_or((long, None), |(n, _)| (n, Some(n.len() + 3)));
            match long_option(&GNU_SED_LONG, name)? {
                (_, Some(role), required) if required || attached.is_some() => {
                    scripted |= matches!(role(0), Role::Script(_) | Role::File(_));
                    value = Some((role, attached));
                }
                (_, None, _) if attached.is_some() => return None,
                _ => {}
            }
        } else {
            let bsd = reading == Reading::Bsd;
            for (i, ch) in t.char_indices().skip(1) {
                let rest = (i + 1 < t.len()).then_some(i + 1);
                let take: Taker = match ch {
                    'n' | 'E' | 'r' | 's' | 'u' | 'z' => continue,
                    'a' | 'l' if bsd => continue,
                    'b' if !bsd => continue,
                    'e' => Role::Script,
                    'f' => Role::File,
                    'I' if bsd => |_| Role::Value,
                    'l' => |_| Role::Value,
                    'i' if bsd => |_| Role::Value,
                    // GNU's `-i[SUFFIX]`: only an attached suffix
                    'i' => {
                        if rest.is_some() {
                            roles[k] = Some(Role::Value);
                        }
                        break;
                    }
                    _ => return None,
                };
                scripted |= matches!(ch, 'e' | 'f');
                value = Some((take, rest));
                break;
            }
        }
        if let Some((role, attached)) = value {
            match attached {
                Some(at) => roles[k] = Some(role(at)),
                None => {
                    k += 1;
                    if k >= n {
                        return None;
                    }
                    roles[k] = Some(role(0));
                }
            }
        }
        k += 1;
    }
    let mut files = positional.into_iter();
    if !scripted {
        roles[files.next()?] = Some(Role::Script(0));
    }
    for f in files {
        roles[f] = Some(Role::File(0));
    }
    Some(roles)
}

/// A sed command's program: its scripts (each `-e` value, or the first operand) joined as sed joins them, read under
/// each reading of its options, as the sed of that reading reads a script (`sed::effects`). What any of them does is
/// the program's; one no reading accepts is held as too complex. A word is a name when every reading takes it as a
/// script it accepts, an `-i` suffix or `-l` length, or a file operand that ends in `/` (a directory, whose bytes sed
/// never reads). When no reading accepts the options, sed runs nothing, and each word is still read as a script, so
/// that an option this does not know hides none.
fn sed_program(operands: &[&Token]) -> Program {
    let readings: Vec<(Reading, Vec<Option<Role>>)> =
        [Reading::Bsd, Reading::Gnu, Reading::GnuPosix]
            .into_iter()
            .filter_map(|r| Some((r, sed_roles(operands, r)?)))
            .collect();
    let mut effects = Effects::default();
    if readings.is_empty() {
        for o in operands {
            for dialect in [Dialect::Gnu, Dialect::Bsd] {
                effects.add(sed::effects(&[o.text.as_str()], dialect).unwrap_or_default());
            }
        }
        return Program {
            names: Vec::new(),
            effects,
        };
    }
    let mut accepted = Vec::new();
    for (reading, roles) in &readings {
        let chunks: Vec<&str> = roles
            .iter()
            .zip(operands)
            .filter_map(|(role, o)| match role {
                Some(Role::Script(at)) => Some(&o.text[*at..]),
                _ => None,
            })
            .collect();
        let dialect = if *reading == Reading::Bsd {
            Dialect::Bsd
        } else {
            Dialect::Gnu
        };
        let done = sed::effects(&chunks, dialect);
        accepted.push(done.is_some());
        effects.add(done.unwrap_or_default());
    }
    if !accepted.contains(&true) {
        effects.computed = true;
    }
    let names = (0..operands.len())
        .filter(|&k| {
            let t = operands[k].text.as_str();
            readings
                .iter()
                .zip(&accepted)
                .all(|((_, roles), &ok)| match roles[k] {
                    Some(Role::Script(_)) => ok,
                    Some(Role::File(at)) => t.len() > at && t.ends_with('/'),
                    Some(Role::Value) => true,
                    None => false,
                })
        })
        .collect();
    Program { names, effects }
}

/// What an awk option's value is: a name (`-F`'s separator, `-v`'s assignment), a file awk reads or writes (judged as
/// an operand), program text (gawk's `-e` and `--source`), or an extension gawk loads (`-l`), whose code the guard
/// cannot read.
#[derive(Clone, Copy, PartialEq)]
enum AwkValue {
    Name,
    File,
    Source,
    Load,
}

/// gawk's long options, each with its value and whether that value is required (the next word or after `=`); the
/// others take one only after `=`. getopt_long takes any unambiguous prefix (`--so`).
const GAWK_LONG: [(&str, Option<AwkValue>, bool); 29] = [
    ("assign", Some(AwkValue::Name), true),
    ("bignum", None, false),
    ("characters-as-bytes", None, false),
    ("copyright", None, false),
    ("csv", None, false),
    ("debug", Some(AwkValue::File), false),
    ("dump-variables", Some(AwkValue::File), false),
    ("exec", Some(AwkValue::File), true),
    ("field-separator", Some(AwkValue::Name), true),
    ("file", Some(AwkValue::File), true),
    ("gen-pot", None, false),
    ("help", None, false),
    ("include", Some(AwkValue::File), true),
    ("lint", Some(AwkValue::Name), false),
    ("lint-old", None, false),
    ("load", Some(AwkValue::Load), true),
    ("no-optimize", None, false),
    ("non-decimal-data", None, false),
    ("optimize", None, false),
    ("posix", None, false),
    ("pretty-print", Some(AwkValue::File), false),
    ("profile", Some(AwkValue::File), false),
    ("re-interval", None, false),
    ("sandbox", None, false),
    ("source", Some(AwkValue::Source), true),
    ("trace", None, false),
    ("traditional", None, false),
    ("use-lc-numeric", None, false),
    ("version", None, false),
];

/// The short options of gawk, mawk, busybox awk and the one true awk that take no value, and those that take one
/// only attached (`-d[FILE]`, `-L[fatal]`).
const AWK_FLAGS: &str = "bcCghIkMnNOPrsStVY";
const AWK_ATTACHED: &str = "dDoLp";

/// An awk command's program: its program operand (when no `-f`, `-E` or `-e` gives the program) and each `-e` or
/// `--source` text, read as every awk reads them (`awk::effects`, with a bracket expression in a regex read whole and
/// not). What any reading does is the program's; a program text no reading accepts is held as too complex. A program
/// text is a name when every reading accepts it and, for the program operand, no option follows it (busybox awk
/// permutes, so a later `-f` makes it a file). An option no awk here takes (mawk's `-W`) hides which word is the
/// program: then each word is read as a program, and none is a name.
fn awk_program(operands: &[&Token]) -> Program {
    let n = operands.len();
    let mut sources: Vec<(usize, usize)> = Vec::new();
    let mut program_given = false;
    let mut effects = Effects::default();
    let mut known = true;
    let mut k = 0;
    'options: while k < n {
        let t = operands[k].text.as_str();
        if t == "--" {
            k += 1;
            break;
        }
        if !t.starts_with('-') || t == "-" {
            break;
        }
        k += 1;
        if t == "-safe" || t == "-version" {
            continue;
        }
        // the option's value and where it starts: attached in this word, or the next word
        let mut value: Option<(AwkValue, Option<usize>)> = None;
        let mut last = false;
        if let Some(long) = t.strip_prefix("--") {
            let (name, attached) = long
                .split_once('=')
                .map_or((long, None), |(n, _)| (n, Some(n.len() + 3)));
            let Some((name, kind, required)) = long_option(&GAWK_LONG, name) else {
                known = false;
                break;
            };
            last = name == "exec";
            program_given |= name == "file" || name == "exec";
            if let Some(kind) = kind.filter(|_| required || attached.is_some()) {
                value = Some((kind, attached));
            }
        } else {
            for (i, ch) in t.char_indices().skip(1) {
                let rest = (i + 1 < t.len()).then_some(i + 1);
                let kind = match ch {
                    c if AWK_FLAGS.contains(c) => continue,
                    c if AWK_ATTACHED.contains(c) => break,
                    'F' | 'v' => AwkValue::Name,
                    'f' | 'E' | 'i' => AwkValue::File,
                    'e' => AwkValue::Source,
                    'l' => AwkValue::Load,
                    _ => {
                        known = false;
                        break 'options;
                    }
                };
                last = ch == 'E';
                program_given |= matches!(ch, 'f' | 'E');
                value = Some((kind, rest));
                break;
            }
        }
        if let Some((kind, attached)) = value {
            let at = match attached {
                Some(at) => (k - 1, at),
                None => {
                    k += 1;
                    (k - 1, 0)
                }
            };
            match kind {
                AwkValue::Source if at.0 < n => {
                    sources.push(at);
                    program_given = true;
                }
                AwkValue::Load => effects.computed = true,
                _ => {}
            }
        }
        if last {
            break;
        }
    }
    if !known {
        for o in operands.iter().filter(|o| !o.text.starts_with('-')) {
            for brackets in [Brackets::Whole, Brackets::Ignored] {
                effects.add(awk::effects(&o.text, brackets).unwrap_or_default());
            }
        }
        return Program {
            names: Vec::new(),
            effects,
        };
    }
    let operand = (!program_given && k < n).then_some(k);
    if let Some(k) = operand {
        sources.push((k, 0));
    }
    let mut names = Vec::new();
    for &(k, at) in &sources {
        let text = &operands[k].text[at..];
        let mut accepted = 0;
        for brackets in [Brackets::Whole, Brackets::Ignored] {
            if let Some(done) = awk::effects(text, brackets) {
                accepted += 1;
                effects.add(done);
            }
        }
        if accepted == 0 {
            effects.computed = true;
        }
        let later_option = Some(k) == operand
            && operands[k + 1..]
                .iter()
                .any(|o| o.text.starts_with('-') && o.text != "-");
        if accepted == 2 && at == 0 && !later_option {
            names.push(k);
        }
    }
    Program { names, effects }
}
