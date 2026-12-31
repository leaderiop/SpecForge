//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the wrapper walk of `resolveCommand`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #5514 (`splitEnvString`, `ENV_S_READINGS`): `env -S STRING` (`--split-string`) splits STRING into
//! words by env's own rules, not the shell's, and runs them as its command. The words stand where the option stood (`command::resolve`); they are argv, never a shell script,
//! so `env -S 'echo ; cat .env'` runs `echo` with three words. env's splitting differs between builds, and the values
//! of `${NAME}` are not known here, so a line holding the option is scanned once per reading (`READINGS`), and a
//! read or a spawn any reading finds is the denial.

use std::cell::Cell;

/// How env decodes a backslash: GNU coreutils; FreeBSD and macOS (a backslash before a blank is that blank); uutils
/// coreutils, Ubuntu's env since 25.10 (a backslash before a newline is removed, in quotes too, and a comment ends at a
/// newline, not at the end of the string).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Escapes {
    Gnu,
    Bsd,
    Uutils,
}

/// A reading of an `env -S` string: its escapes, and `${NAME}` kept as written or dropped as an unset name expands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Dialect {
    pub escapes: Escapes,
    pub drop_vars: bool,
}

const fn dialect(escapes: Escapes, drop_vars: bool) -> Option<Dialect> {
    Some(Dialect { escapes, drop_vars })
}

/// The readings in upstream's order. `None` skips the string as the option's value, as before #5514; it runs on every
/// line, and the six splitting readings run only when a line holds the option.
pub(super) const READINGS: [Option<Dialect>; 7] = [
    None,
    dialect(Escapes::Gnu, false),
    dialect(Escapes::Bsd, false),
    dialect(Escapes::Uutils, false),
    dialect(Escapes::Gnu, true),
    dialect(Escapes::Bsd, true),
    dialect(Escapes::Uutils, true),
];

// shortcut: one thread-local reading, as upstream's module flags and `shell::READING`; thread it as a parameter if the
// scan ever runs on more than one thread.
thread_local! {
    /// The reading the scans apply; the GNU split outside `each_reading`, as upstream's default.
    static READING: Cell<Option<Dialect>> = const { Cell::new(READINGS[1]) };
    /// Whether a scan met a split option, so the splitting readings run.
    static SEEN: Cell<bool> = const { Cell::new(false) };
}

/// The reading the scans apply now: `None` reads a split option's string as its value.
pub(super) fn reading() -> Option<Dialect> {
    READING.get()
}

/// Notes that a scan met a split option.
pub(super) fn seen() {
    SEEN.set(true);
}

/// Runs the scan `f` under each reading until one finds something: the unsplit reading first, then, when it met a
/// split option, the six splitting readings. The reading before it is restored, even if `f` panics.
pub(super) fn each_reading<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
    struct Restore(Option<Dialect>, bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            READING.set(self.0);
            SEEN.set(self.1);
        }
    }
    let _restore = Restore(READING.get(), SEEN.replace(false));
    for (k, r) in READINGS.into_iter().enumerate() {
        if k > 0 && !SEEN.get() {
            break;
        }
        READING.set(r);
        if let Some(hit) = f() {
            return Some(hit);
        }
    }
    None
}

const BLANKS: &str = " \t\n\u{b}\u{c}\r";

/// The character `\c` stands for, for env's escapes `\f \n \r \t \v`.
fn escaped(c: char) -> Option<char> {
    Some(match c {
        'f' => '\u{c}',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'v' => '\u{b}',
        _ => return None,
    })
}

/// The index just past a `${NAME}` starting at `i`, if one does.
fn var_end(s: &[char], i: usize) -> Option<usize> {
    if s.get(i + 1) != Some(&'{') {
        return None;
    }
    let first = *s.get(i + 2)?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let name = s[i + 2..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || **c == '_')
        .count();
    (s.get(i + 2 + name) == Some(&'}')).then_some(i + 3 + name)
}

/// The words `env -S` splits `value` into under `d` (upstream's `splitEnvString`): blanks separate outside quotes;
/// single quotes keep everything but `\\` and `\'`; outside them `\_` separates (a space inside double quotes), `\c`
/// ends the string, `\f \n \r \t \v` are those characters and `\" \# \$ \' \\` the character itself; `#` starting a
/// word starts a comment; `${NAME}` is kept as written or, under `drop_vars`, deleted; any other `$` ends the
/// string. Where env would reject the string, the words read up to that point are returned.
pub(super) fn split(value: &str, d: Dialect) -> Vec<String> {
    let s: Vec<char> = value.chars().collect();
    let (mut words, mut word, mut in_word, mut quote) = (Vec::new(), String::new(), false, None);
    let mut end = |word: &mut String, in_word: &mut bool| {
        if std::mem::take(in_word) {
            words.push(std::mem::take(word));
        }
    };
    let mut i = 0;
    while let Some(&ch) = s.get(i) {
        i += 1;
        if d.escapes == Escapes::Uutils && ch == '\\' && s.get(i) == Some(&'\n') {
            i += 1;
            continue;
        }
        if quote == Some('\'') {
            if ch == '\'' {
                quote = None;
            } else if ch == '\\' && matches!(s.get(i), Some('\\' | '\'')) {
                word.push(s[i]);
                i += 1;
            } else {
                word.push(ch);
            }
            continue;
        }
        if ch == '"' || ch == '\'' && quote.is_none() {
            quote = if quote == Some(ch) { None } else { Some(ch) };
            in_word = true;
            continue;
        }
        if quote.is_none() && BLANKS.contains(ch) {
            end(&mut word, &mut in_word);
            continue;
        }
        if quote.is_none() && ch == '#' && !in_word {
            match s[i..].iter().position(|&c| c == '\n') {
                Some(eol) if d.escapes == Escapes::Uutils => i += eol + 1,
                _ => break,
            }
            continue;
        }
        if ch == '$' {
            if s.get(i) != Some(&'{') {
                break;
            }
            if d.drop_vars
                && let Some(after) = var_end(&s, i - 1)
            {
                i = after;
                continue;
            }
        }
        if ch == '\\' {
            let next = s.get(i).copied();
            i += 1;
            match next {
                Some('_') if quote.is_none() => {
                    end(&mut word, &mut in_word);
                    continue;
                }
                Some('_') => word.push(' '),
                Some(n) if escaped(n).is_some() => word.extend(escaped(n)),
                Some(n) if "\"#$'\\".contains(n) => word.push(n),
                Some(n) if d.escapes == Escapes::Bsd && BLANKS.contains(n) => word.push(n),
                // `\c`, or an escape env rejects
                _ => break,
            }
            in_word = true;
            continue;
        }
        word.push(ch);
        in_word = true;
    }
    end(&mut word, &mut in_word);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    const GNU: Dialect = Dialect {
        escapes: Escapes::Gnu,
        drop_vars: false,
    };

    #[test]
    fn env_splits_as_env_does_not_as_a_shell() {
        let bsd = Dialect {
            escapes: Escapes::Bsd,
            ..GNU
        };
        let uutils = Dialect {
            escapes: Escapes::Uutils,
            ..GNU
        };
        let dropped = Dialect {
            drop_vars: true,
            ..GNU
        };
        let rows: [(&str, Dialect, &[&str]); 12] = [
            ("echo ; cat .env", GNU, &["echo", ";", "cat", ".env"]),
            (r#"sh -c "cat .env""#, GNU, &["sh", "-c", "cat .env"]),
            (r"a\_b", GNU, &["a", "b"]),
            (r#""a\_b""#, GNU, &["a b"]),
            (r"a\tb", GNU, &["a\tb"]),
            (r"cat .env\c ignored", GNU, &["cat", ".env"]),
            ("cat a#b # c", GNU, &["cat", "a#b"]),
            ("a ${X} b", GNU, &["a", "${X}", "b"]),
            ("a ${X} b", dropped, &["a", "b"]),
            (r"a\ b", bsd, &["a b"]),
            ("a # c\nb", uutils, &["a", "b"]),
            ("'' x", GNU, &["", "x"]),
        ];
        for (value, d, want) in rows {
            assert_eq!(split(value, d), want, "{value:?} {d:?}");
        }
    }
}
