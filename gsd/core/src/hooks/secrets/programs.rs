//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the search-operand carve-out of `findSecretRead`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A sed script and an awk program are names when they open no file (`[program-operands]`): `sed 's/\.env/x/' f` and
//! `awk '/\.env/' f` read `f` only, as a search pattern is a name (#5884). A script that can open a file stays a word
//! the guard judges: sed's `r`, `R`, `w`, `W` and `e` commands and the `e` and `w` flags of `s` (any command outside
//! the few that only edit the text), and an awk program that holds `getline`, `system`, a pipe, `ARGV`, `ARGC` or a
//! gawk `@` directive. A `-f` script file and every file operand stay reads.

use super::shell::Token;

/// What a word of a sed command is under one reading of its options, with the byte where its value starts (an
/// attached value: `-es/x/y/`).
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Script(usize),
    File(usize),
    /// An option's value that names nothing sed opens: an `-i` suffix.
    Value,
}

/// The role of an option's value, given where the value starts in its word.
type Taker = fn(usize) -> Role;

/// The operands of `sed` that are only names: a script that opens no file, an `-i` suffix, and a file operand that
/// ends in `/` (a directory, whose bytes sed never reads). A word must be one of them under both readings of the
/// options: BSD's bare `-i` takes the next word as its suffix and GNU's takes none (`sed -i '' 's/x/y/' f`). None when
/// an option is outside both tables, or an option follows an operand (GNU permutes, BSD stops).
pub(super) fn sed_operands(operands: &[&Token]) -> Vec<usize> {
    let (Some(bsd), Some(gnu)) = (sed_roles(operands, true), sed_roles(operands, false)) else {
        return Vec::new();
    };
    (0..operands.len())
        .filter(|&k| {
            let t = operands[k].text.as_str();
            [&bsd, &gnu].iter().all(|roles| match roles[k] {
                Some(Role::Script(at)) => inert_sed(&t[at..]),
                Some(Role::File(at)) => t.len() > at && t.ends_with('/'),
                Some(Role::Value) => true,
                None => false,
            })
        })
        .collect()
}

/// Each word's role under one reading of sed's options (`bsd`: a bare `-i` takes the next word).
fn sed_roles(operands: &[&Token], bsd: bool) -> Option<Vec<Option<Role>>> {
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
            continue;
        }
        if !positional.is_empty() {
            return None;
        }
        // the role of the value an option takes, and where it starts in this word when it is attached
        let mut value: Option<(Taker, Option<usize>)> = None;
        if t == "--" {
            end_of_options = true;
        } else if let Some(long) = t.strip_prefix("--") {
            let (name, attached) = long
                .split_once('=')
                .map_or((long, None), |(n, _)| (n, Some(n.len() + 3)));
            match name {
                "expression" => value = Some((Role::Script, attached)),
                "file" => value = Some((Role::File, attached)),
                "in-place" => {
                    if attached.is_some() {
                        roles[k] = Some(Role::Value);
                    }
                }
                "quiet" | "silent" | "regexp-extended" | "separate" | "unbuffered"
                | "null-data" | "zero-terminated" | "posix" | "debug" | "sandbox"
                | "follow-symlinks"
                    if attached.is_none() => {}
                _ => return None,
            }
            scripted |= matches!(name, "expression" | "file");
        } else {
            for (i, ch) in t.char_indices().skip(1) {
                let rest = (i + 1 < t.len()).then_some(i + 1);
                match ch {
                    'n' | 'E' | 'r' | 's' | 'u' | 'z' | 'a' => continue,
                    'e' => value = Some((Role::Script, rest)),
                    'f' => value = Some((Role::File, rest)),
                    'I' => value = Some((|_| Role::Value, rest)),
                    'i' if rest.is_some() => roles[k] = Some(Role::Value),
                    'i' if bsd => value = Some((|_| Role::Value, None)),
                    'i' => {}
                    _ => return None,
                }
                scripted |= matches!(ch, 'e' | 'f');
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

/// Whether a sed script only edits the text it reads: every command one of `s` (flags `g`, `p`, a count, `i`, `m`),
/// `y`, `p`, `P`, `d`, `D`, `n`, `N`, `g`, `G`, `h`, `H`, `x`, `z`, `=`, `q`, `Q`, `l`, `L`, a brace, or a branch or label
/// of letters, behind line, `$` or `/regex/` addresses. A regex with a bracket or a `\c` delimiter is not read (a
/// bracket may hold the delimiter), and a label ends at the first `;`, so this reads every command sed runs.
fn inert_sed(script: &str) -> bool {
    let b = script.as_bytes();
    let mut i = 0;
    let blanks = |i: &mut usize| {
        while matches!(b.get(*i), Some(b' ' | b'\t')) {
            *i += 1;
        }
    };
    loop {
        while matches!(b.get(i), Some(b' ' | b'\t' | b'\n' | b';')) {
            i += 1;
        }
        if i >= b.len() {
            return true;
        }
        for second in [false, true] {
            let Some(next) = address(b, i, second) else {
                return false;
            };
            i = next;
            blanks(&mut i);
            if second || b.get(i) != Some(&b',') {
                break;
            }
            i += 1;
            blanks(&mut i);
        }
        while b.get(i) == Some(&b'!') {
            i += 1;
            blanks(&mut i);
        }
        let Some(&c) = b.get(i) else {
            return false;
        };
        i += 1;
        match c {
            b'{' => continue,
            b'}' | b'p' | b'P' | b'd' | b'D' | b'n' | b'N' | b'g' | b'G' | b'h' | b'H' | b'x'
            | b'z' | b'=' => {}
            b's' => {
                let Some(next) = delimited(b, i, 2) else {
                    return false;
                };
                i = next;
                while matches!(
                    b.get(i),
                    Some(b'g' | b'p' | b'i' | b'I' | b'm' | b'M' | b'0'..=b'9')
                ) {
                    i += 1;
                }
            }
            b'y' => {
                let Some(next) = delimited(b, i, 2) else {
                    return false;
                };
                i = next;
            }
            b'q' | b'Q' | b'l' | b'L' => {
                blanks(&mut i);
                while b.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
            }
            b'b' | b't' | b'T' | b':' => {
                blanks(&mut i);
                while b
                    .get(i)
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
                {
                    i += 1;
                }
            }
            _ => return false,
        }
        blanks(&mut i);
        if !matches!(b.get(i), None | Some(b';' | b'\n' | b'}')) {
            return false;
        }
    }
}

/// The end of the address at `i` (none there is an empty one): a line (GNU's `first~step`, and `+N` or `~N` as the
/// second), `$`, or a `/regex/` with GNU's `I` and `M` flags. None for one this does not read.
fn address(b: &[u8], mut i: usize, second: bool) -> Option<usize> {
    match b.get(i) {
        Some(b'$') => Some(i + 1),
        Some(b'/') => {
            let mut end = delimited(b, i, 1)?;
            while matches!(b.get(end), Some(b'I' | b'M')) {
                end += 1;
            }
            Some(end)
        }
        Some(b'\\') => None,
        Some(c) if c.is_ascii_digit() || (second && matches!(c, b'+' | b'~')) => {
            i += 1;
            while b.get(i).is_some_and(|c| c.is_ascii_digit() || *c == b'~') {
                i += 1;
            }
            Some(i)
        }
        _ => Some(i),
    }
}

/// The end of `parts` texts after the delimiter at `i` (`s/a/b/` is two), each up to the next unescaped delimiter. None
/// for a backslash, newline or non-ASCII delimiter, a bracket in the first text (a regex), or no closing delimiter.
fn delimited(b: &[u8], mut i: usize, parts: usize) -> Option<usize> {
    let delim = *b
        .get(i)
        .filter(|d| d.is_ascii() && !matches!(d, b'\\' | b'\n'))?;
    i += 1;
    for part in 0..parts {
        loop {
            match *b.get(i)? {
                b'\\' => i += 2,
                c if c == delim => break,
                b'[' if part == 0 => return None,
                _ => i += 1,
            }
        }
        i += 1;
    }
    Some(i)
}

/// The operands of `awk` that are only names: its program, when no `-f` gives one and the program opens no file (no
/// `getline`, `system`, pipe, `ARGV`, `ARGC` or gawk `@` directive). Only `-F`, `-v` and `-f` are read, as every awk
/// takes them; any other option, or one after the program, withdraws the carve-out.
pub(super) fn awk_operands(operands: &[&Token]) -> Vec<usize> {
    let mut k = 0;
    while k < operands.len() {
        let t = operands[k].text.as_str();
        if t == "--" {
            k += 1;
            break;
        }
        if !t.starts_with('-') || t == "-" {
            break;
        }
        match t.as_bytes()[1] {
            b'F' | b'v' => k += usize::from(t.len() == 2),
            _ => return Vec::new(),
        }
        k += 1;
    }
    let Some(program) = operands.get(k) else {
        return Vec::new();
    };
    let later_option = operands[k + 1..]
        .iter()
        .any(|o| o.text.starts_with('-') && o.text != "-");
    let opens = ["getline", "system", "|", "ARGV", "ARGC", "@"]
        .iter()
        .any(|s| program.text.contains(s));
    if later_option || opens {
        Vec::new()
    } else {
        vec![k]
    }
}
