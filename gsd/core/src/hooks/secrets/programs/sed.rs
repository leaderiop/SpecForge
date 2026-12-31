//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the search-operand carve-out of `findSecretRead`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! sed's script grammar, as GNU sed 4.9 (`compile.c`) and BSD sed (FreeBSD and macOS `compile.c`) read it, for what a
//! script does besides editing text: `r FILE` and `R FILE` read a file, `e COMMAND` runs a shell command, and `e` with
//! no command and the `s///e` flag run the pattern space, whose text comes from the input. `w FILE`, `W FILE` and the
//! `s///w FILE` flag write a file. One grammar takes every command of both seds; the two read a script differently in
//! three places only, so each reading is one `Dialect`.

use super::Effects;

/// Where GNU and BSD sed read a script differently: GNU ends a regex at the first unescaped delimiter, even inside a
/// bracket expression, ends a label at a `;` or a blank, and carries the text of `a\`, `i\` or `c\` into the next
/// `-e` script (`sed -e '1a\' -e hello`, its manual); BSD reads a bracket expression whole (`s/[/]/x/`) and a label to
/// the end of the line, and ends a text with its `-e` script, so the next one is commands (macOS sed runs `r .env` in
/// `sed -e '1i\' -e 'r .env' f`).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Dialect {
    Gnu,
    Bsd,
}

/// What the script of `chunks` (each `-e` value, joined by a newline as sed joins them) reads, runs and leaves to its
/// input when sed reads it as `dialect` does; none when that sed rejects it, so it runs nothing.
pub(super) fn effects(chunks: &[&str], dialect: Dialect) -> Option<Effects> {
    let script = chunks.join("\n");
    let mut ends = Vec::with_capacity(chunks.len());
    let mut at = 0;
    for chunk in chunks {
        at += chunk.len();
        ends.push(at);
        at += 1;
    }
    let mut p = Script {
        b: script.as_bytes(),
        i: 0,
        bsd: dialect == Dialect::Bsd,
        ends,
    };
    let mut out = Effects::default();
    loop {
        while matches!(p.peek(), Some(b' ' | b'\t' | b'\n' | b'\r' | b';')) {
            p.i += 1;
        }
        match p.peek() {
            None => return Some(out),
            Some(b'#') => {
                p.line();
                continue;
            }
            _ => {}
        }
        p.address(false)?;
        p.blanks();
        if p.peek() == Some(b',') {
            p.i += 1;
            p.blanks();
            p.address(true)?;
            p.blanks();
        }
        while p.peek() == Some(b'!') {
            p.i += 1;
            p.blanks();
        }
        let c = p.next()?;
        match c {
            b'{' => continue,
            b'}' | b'=' | b'd' | b'D' | b'F' | b'g' | b'G' | b'h' | b'H' | b'n' | b'N' | b'p'
            | b'P' | b'x' | b'z' => {}
            b'a' | b'i' | b'c' => {
                p.text();
                continue;
            }
            b':' | b'b' | b't' | b'T' | b'v' => {
                p.label();
                continue;
            }
            b'l' | b'L' | b'q' | b'Q' => {
                p.blanks();
                while p.peek().is_some_and(|c| c.is_ascii_digit()) {
                    p.i += 1;
                }
            }
            b'r' | b'R' | b'w' | b'W' => {
                let name = p.filename();
                if name.is_empty() {
                    return None;
                }
                if matches!(c, b'r' | b'R') {
                    out.reads.push(name);
                }
                continue;
            }
            b'e' => {
                let command = p.filename();
                if command.trim().is_empty() {
                    out.computed = true;
                } else {
                    out.runs.push(command);
                }
                continue;
            }
            b's' => {
                let delim = p.delimiter()?;
                p.delimited(delim, true)?;
                p.delimited(delim, false)?;
                loop {
                    match p.peek() {
                        Some(
                            b'g' | b'p' | b'i' | b'I' | b'm' | b'M' | b'0'..=b'9' | b' ' | b'\t',
                        ) => {
                            p.i += 1;
                        }
                        Some(b'e') => {
                            p.i += 1;
                            out.computed = true;
                        }
                        Some(b'w') => {
                            p.i += 1;
                            if p.filename().is_empty() {
                                return None;
                            }
                            break;
                        }
                        _ => break,
                    }
                }
            }
            b'y' => {
                let delim = p.delimiter()?;
                p.delimited(delim, false)?;
                p.delimited(delim, false)?;
            }
            _ => return None,
        }
        p.end_of_command()?;
    }
}

/// A script being read, at byte `i`.
struct Script<'a> {
    b: &'a [u8],
    i: usize,
    bsd: bool,
    /// Where each `-e` script ends: the newline that joins it to the next.
    ends: Vec<usize>,
}

impl Script<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }

    fn blanks(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.i += 1;
        }
    }

    /// The rest of the line, its newline taken.
    fn line(&mut self) -> &str {
        let start = self.i;
        while self.peek().is_some_and(|c| c != b'\n') {
            self.i += 1;
        }
        let text = std::str::from_utf8(&self.b[start..self.i]).unwrap_or_default();
        self.i = (self.i + 1).min(self.b.len());
        text
    }

    /// A file name or a command: the rest of the line after the blanks (GNU's `read_filename`, BSD's `duptoeol`).
    fn filename(&mut self) -> String {
        self.blanks();
        self.line().to_string()
    }

    /// The text of `a`, `i` and `c`: after a `\` and a newline, or on the same line (GNU's one-liner), up to the first
    /// newline no backslash escapes.
    fn text(&mut self) {
        self.blanks();
        if self.peek() == Some(b'\\') {
            self.i += 1;
            if self.peek() == Some(b'\n') {
                self.i += 1;
                if self.chunk_ended() {
                    return;
                }
            }
        }
        while let Some(c) = self.next() {
            match c {
                b'\\' => {
                    self.i = (self.i + 1).min(self.b.len());
                    if self.chunk_ended() {
                        return;
                    }
                }
                b'\n' => break,
                _ => {}
            }
        }
    }

    /// Whether the newline just taken ends an `-e` script under BSD's reading.
    fn chunk_ended(&self) -> bool {
        self.bsd && self.ends.binary_search(&(self.i - 1)).is_ok()
    }

    /// A label: GNU's ends at a `;` or a blank, BSD's at the end of the line.
    fn label(&mut self) {
        self.blanks();
        while let Some(c) = self.peek() {
            if c == b'\n' || (!self.bsd && matches!(c, b';' | b' ' | b'\t')) {
                break;
            }
            self.i += 1;
        }
    }

    /// The end of a command: blanks, then a `;` or a newline, or a `}` or a `#` the next command reads.
    fn end_of_command(&mut self) -> Option<()> {
        self.blanks();
        match self.peek() {
            None | Some(b'}' | b'#') => Some(()),
            Some(b';' | b'\n' | b'\r') => {
                self.i += 1;
                Some(())
            }
            _ => None,
        }
    }

    /// An address, none where there is none: a line (GNU's `first~step`, and `+N` or `~N` as the second), `$`, or a
    /// `/regex/` or `\cregexc` with GNU's `I` and `M` flags.
    fn address(&mut self, second: bool) -> Option<()> {
        match self.peek() {
            Some(b'$') => self.i += 1,
            Some(b'/') => {
                self.i += 1;
                self.delimited(b'/', true)?;
                self.regex_flags();
            }
            Some(b'\\') => {
                self.i += 1;
                let delim = self.delimiter()?;
                self.delimited(delim, true)?;
                self.regex_flags();
            }
            Some(c) if c.is_ascii_digit() || (second && matches!(c, b'+' | b'~')) => {
                self.i += 1;
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == b'~') {
                    self.i += 1;
                }
            }
            _ => {}
        }
        Some(())
    }

    fn regex_flags(&mut self) {
        while matches!(self.peek(), Some(b'I' | b'M')) {
            self.i += 1;
        }
    }

    /// The delimiter of `s`, `y` or a `\c` address: any ASCII byte but a backslash and a newline.
    fn delimiter(&mut self) -> Option<u8> {
        self.next()
            .filter(|d| d.is_ascii() && !matches!(d, b'\\' | b'\n'))
    }

    /// One text up to the next unescaped `delim`, which it takes; none at a newline or the end. In a regex BSD reads
    /// a bracket expression whole, so a delimiter inside one does not end it (`compile_ccl`).
    fn delimited(&mut self, delim: u8, regex: bool) -> Option<()> {
        loop {
            match self.next()? {
                b'\\' => {
                    self.next()?;
                }
                b'\n' => return None,
                c if c == delim => return Some(()),
                b'[' if regex && self.bsd => self.bracket()?,
                _ => {}
            }
        }
    }

    /// The rest of a bracket expression after its `[`, as BSD's `compile_ccl` reads it: a leading `^` and `]`, and
    /// `[.`, `[:` and `[=` classes up to their own close.
    fn bracket(&mut self) -> Option<()> {
        if self.peek() == Some(b'^') {
            self.i += 1;
        }
        if self.peek() == Some(b']') {
            self.i += 1;
        }
        loop {
            match self.next()? {
                b']' => return Some(()),
                b'\n' => return None,
                b'[' if matches!(self.peek(), Some(b'.' | b':' | b'=')) => {
                    let kind = self.next()?;
                    while !(self.next()? == kind && self.peek() == Some(b']')) {}
                    self.i += 1;
                }
                _ => {}
            }
        }
    }
}
