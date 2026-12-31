//! Text whose shape is a credential, whatever key holds it (ADR 0230): the user information of a URL's authority
//! (`https://user:pass@host`, or a user name alone that looks like a token), and a token of a known issuer in its real
//! format (`ghp_…`, `github_pat_…`, `glpat-…`, Slack's `xoxb-…`, `sk-…`, `AKIA…`). A snippet of `specforge.json` masks
//! such a value even where the schema or an extension declares its member, and every escape of the display door masks
//! it on the raw text before it escapes (`crate::remedy`, D-25, D-26), so a message, a row, a log line or a snippet
//! shows none, whoever wrote the text (`specforge.json` or a `.spec` file). Data a program acts on (a path, a file's
//! text, an edit) goes through the data door, which never masks.
//!
//! Each shape is precise, so a value that only resembles one is shown whole: user information exists only inside a
//! `scheme://` authority (RFC 3986), so `npm:x@1`, `cov:js:@scope/…`, `image:tag@sha256:…` and `mailto:` hold none; and a
//! token is a whole run of letters, digits, `_` and `-` in its issuer's documented length and characters, so
//! `xoxo-hugs`, `sk-learn-pipeline` and `sk-admin-Dashboard-v2-Final` are words (a phrase after `sk-` is shown whole
//! when every segment between `-` and `_` is a word). A token whose prefix and format are fixed ([`fixed`]: GitHub's,
//! GitLab's, AWS's) is one beside a `-` or a `_` that joins it to other text too (`backup-ghp_…_old`, D-35(2)), and only
//! its own characters are masked; one of a looser format (`sk-…`, Slack's) is not, since a phrase may end in it. A URL
//! is read wherever it starts in a
//! token (`+https://…`), and a credential behind a percent-escape (`%E2%80%AEsk-…`, as the `url` crate writes a
//! registry address) is found in the decoded text; one behind an escape another writer made (`\tghp_…`) is found with
//! the escape read as a boundary ([`escapes`] names each form read: a backslash and what follows it, Rust's Debug and
//! `escape_*`, bstr's, serde_json's, toml's, YAML's, C's octal and Python's `\U`, and caret notation; in the decoded
//! text too, `%5Ct`), so masking what any of those writers wrote finds every key the raw text held (D-27(2),
//! D-28(6)). A terminal escape, raw or escaped (`\u{1b}[2Jghp_…`, `\u{1b}(Bghp_…`), is also read as one boundary, whole
//! as a terminal reads it and up to where it may have been cut (`\u{1b}[1ghp_…`), so a key joined to its last byte is
//! found too (D-32(1), D-33(5), [`terminal_escape`]). A form no reading names (an HTML entity, `M-` notation) is read
//! only by the characters around it.
//!
//! The readings cost time and memory linear in the text (D-28(5)): each reads every byte a bounded number of times
//! (a braced `\u{…}` looks at most 7 bytes for its `}`), and they are built in turn, each dropped before the next, so
//! one mask holds at most two readings of the text beside it; what each finds is merged into what was found as it is
//! read, so a line dense with credentials holds no list per reading (`tests/mask_cost.rs` bounds both, on such a line
//! too).
//!
//! The reading is on the safe side (D-27(3), D-28(3)): it masks text that holds no key when an escape's letter
//! joined a key's prefix, so `C:\work\ask-ProjectAlphaNotes2024Report\x.txt` is `C:\work\a‹masked›\x.txt` (the `\a`
//! read as an escape leaves `sk-` and a 27-character body, a bare key's shape), and an escaped JSON array
//! `[\"http://localhost:8080\",\"ops@example.com\"]` reads its escaped quotes as boundaries that end no user
//! information, so the URL and the address are masked as one. Intended; pinned by `credential_shape/escaped.rs`.

use std::borrow::Cow;
use std::ops::Range;

mod covered;
use covered::Covered;

/// Whether a byte is one the issuer writes.
type Character = fn(&u8) -> bool;

/// Each token of a fixed format: its prefix, how many characters its issuer writes after it, and which.
const FIXED: &[(&str, usize, Character)] = &[
    // GitHub: a classic token (personal, OAuth, user-to-server, server-to-server, refresh) is its prefix and 36
    // base62 characters (30 random and a 6-character checksum).
    ("ghp_", 36, u8::is_ascii_alphanumeric),
    ("gho_", 36, u8::is_ascii_alphanumeric),
    ("ghu_", 36, u8::is_ascii_alphanumeric),
    ("ghs_", 36, u8::is_ascii_alphanumeric),
    ("ghr_", 36, u8::is_ascii_alphanumeric),
    // GitHub: a fine-grained personal access token is `github_pat_` and 82 letters, digits and `_`.
    ("github_pat_", 82, |c| {
        c.is_ascii_alphanumeric() || *c == b'_'
    }),
    // AWS: an access key id is `AKIA` (long-term) or `ASIA` (temporary) and 16 upper-case letters or digits.
    ("AKIA", 16, |c| c.is_ascii_uppercase() || c.is_ascii_digit()),
    ("ASIA", 16, |c| c.is_ascii_uppercase() || c.is_ascii_digit()),
];

/// GitLab: a personal access token is `glpat-` and 20 or more letters, digits, `_` and `-`.
const GITLAB: (&str, usize) = ("glpat-", 20);

/// Whether what follows an issuer's prefix in a run is a body the issuer writes.
type Body = fn(&str) -> bool;

/// Each token of a looser format: the prefix it starts with, and whether what follows the prefix is a body the issuer
/// writes. One is a whole run of letters, digits, `_` and `-`, so the body is all of the run after its prefix.
const FORMATS: &[(&str, Body)] = &[
    // Slack: `xox` and the token type (a app, b bot, e rotating, p user, r refresh, s session), or an app-level
    // `xapp`, then a numeric id ended by `-`, then ids and the secret.
    ("xoxa-", slack),
    ("xoxb-", slack),
    ("xoxe-", slack),
    ("xoxp-", slack),
    ("xoxr-", slack),
    ("xoxs-", slack),
    ("xapp-", slack),
    // OpenAI, Anthropic, OpenRouter and DeepSeek: `sk-` and a body in one of their families.
    ("sk-", secret_key),
];

/// What a masked part of a value is written as in a message: what a reply hands a model or a person for a credential,
/// so a write that would put it in a file is refused (MCP, E125). Distinctive (D-28(2)): ordinary text never holds it
/// (`‹masked›` is a rating, a card's mask, a glob or markdown's bold), and it is no token and no user information, so
/// masking it again changes nothing.
pub const MASK: &str = "‹masked›";

/// What a refusal says after it listed the values `quoted` (raw), when it shows one of them masked (D-35(12)): what the
/// caller was shown is not the value, so it cannot be sent. Nothing otherwise.
pub fn not_sent(quoted: &str) -> &'static str {
    if holds_a_credential(quoted) {
        "; a value shown as ‹masked› reads as a credential: it cannot be sent as shown"
    } else {
        ""
    }
}

/// Whether `text` holds a credential: a URL's user information or a known issuer's token.
pub fn holds_a_credential(text: &str) -> bool {
    !credentials(text, false).is_empty()
}

/// `text` with each credential it holds written as [`MASK`]: a URL keeps its scheme and host
/// (`https://‹masked›@host`), a token is replaced whole. The text itself when it holds none. The single mask: private to this crate (D-24), and
/// the first step of every escape ([`crate::remedy::printable`] and its family, D-25), so outside this crate text
/// is masked only by being escaped.
pub(crate) fn redacted(text: &str) -> Cow<'_, str> {
    masked(text, &credentials(text, false))
}

/// [`redacted`] `text`, and where its byte `at` lands in what that writes: moved by each credential that ends at or
/// before it; one inside a credential lands as far into its [`MASK`] as it was into the credential, at most its end,
/// on a character of the mask (it is wider than a byte at each end).
pub(crate) fn redacted_at(text: &str, at: usize) -> (Cow<'_, str>, usize) {
    let found = credentials(text, false);
    let mut moved = at;
    for range in found.ranges() {
        if range.end <= at {
            moved = moved + MASK.len() - range.len();
        } else if range.start < at {
            let into = at - range.start;
            moved = moved + MASK.floor_char_boundary(into.min(MASK.len())) - into;
        }
    }
    (masked(text, &found), moved)
}

/// [`redacted`] for a value that is an authority by its place (a host of `effects.http.hosts`): its user information
/// is masked with no scheme written (`u:p1@p2@h` is `‹masked›@h`). Its raw text masked and kept raw, for a message that
/// quotes it and then goes through the door whole; it takes text, which an [`crate::remedy::Escaped`] is not.
pub fn redacted_authority(text: &str) -> Cow<'_, str> {
    masked(text, &credentials(text, true))
}

/// `text` with each range of `found` written as [`MASK`].
fn masked<'t>(text: &'t str, found: &Covered) -> Cow<'t, str> {
    if found.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for range in found.ranges() {
        out.push_str(&text[at..range.start]);
        out.push_str(MASK);
        at = range.end;
    }
    out.push_str(&text[at..]);
    Cow::Owned(out)
}

/// `value` with each string it holds, and each object key, [`redacted`]: a value of `specforge.json` as a listing or
/// a hover echoes it to a person or an agent, so every surface that shows the value shows the same masked text. What
/// the host hands an extension stays the value itself. It takes a JSON value, which an
/// [`crate::remedy::Escaped`] is not.
pub fn redacted_value(value: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::String(text) => Value::String(redacted(text).into_owned()),
        Value::Array(items) => Value::Array(items.iter().map(redacted_value).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (redacted(key).into_owned(), redacted_value(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The byte ranges of the credentials in `text`, in order and disjoint: those [`found_in`] the text as written, and
/// those found in each reading of it, widened to the bytes they were read from: its percent-decoded form, its escapes
/// read as boundaries ([`escapes`]), and the escapes of its percent-decoded form. A URL the `url` crate wrote (a
/// registry address) percent-encodes a control, a bidirectional character, a space or a letter wider than a byte, so a
/// key right after one (`p%E2%80%AEsk-…`) starts no token as written, and does once decoded (D-20(1)). An escape
/// another writer made (Rust's Debug, `escape_debug`, serde_json, a guest's message) joins its letters to a key after
/// it (`\tghp_…`), so that key starts no token as written, and does once the escape is a boundary (D-27(2)); a
/// percent-encoded escape (`%5Ctghp_…`) does once decoded and read (D-28(6)).
///
/// Each reading is built, read and dropped in turn, and maps a credential back by reading the text again
/// ([`origins`]), never by a table of where each byte came from; what each reading finds is merged into what was found
/// as it is found ([`Covered`], two bits a byte), so one mask holds at most the decoded text and its reading beside
/// `text`, however many credentials they hold (D-28(5), D-29(5)).
fn credentials(text: &str, authority: bool) -> Covered {
    let mut found = Covered::new(text.len());
    found_in(text, authority, &mut found);
    if !text.contains(['%', '\\', '^', '\u{1b}', '\u{90}', '\u{9b}', '\u{9d}']) {
        return found;
    }
    if let Some(decoded) = reading(text, percent_escapes) {
        let mut within = Covered::new(decoded.len());
        found_in(&decoded, authority, &mut within);
        escaped_in(&decoded, authority, &mut within);
        drop(decoded);
        origins(text, percent_escapes, &within, &mut found);
    }
    escaped_in(text, authority, &mut found);
    found
}

/// The credentials found in `text`'s readings of its escapes, added to `found`: each escape read as a boundary
/// ([`escapes`]), then, when `text` may hold one, each terminal escape ([`terminal_escape`]) with what introduces it,
/// once up to where it may have been cut and once whole. All three are read, so a key right after the introducer
/// (`\u{9b}ghp_…`, which a terminal shows but for its first letter), one after its parameters (`\u{1b}[1ghp_…`) and one
/// right after the whole of it (`\u{1b}[2Jghp_…`, `\u{1b}(Bghp_…`) are each found.
fn escaped_in(text: &str, authority: bool, found: &mut Covered) {
    // ESC, DCS, CSI or OSC: raw, or the letter or the code an escape names it by (hex, octal, caret).
    let may_hold_one = text.contains(['\u{1b}', '\u{90}', '\u{9b}', '\u{9d}'])
        || [
            "1b", "1B", "33", "\\e", "\\E", "^[", "90", "9b", "9B", "9d", "9D", "220", "235",
        ]
        .iter()
        .any(|named| text.contains(named));
    let readers: &[Reader] = match may_hold_one {
        true => &[escapes, cut_sequences, sequences],
        false => &[escapes],
    };
    for &reader in readers {
        if let Some(read) = reading(text, reader) {
            let mut within = Covered::new(read.len());
            found_in(&read, authority, &mut within);
            drop(read);
            origins(text, reader, &within, found);
        }
    }
}

/// A reading of a text: it walks the text once, in order, and hands each character it reads with the bytes of the
/// text that character was read from, every byte read once (the bytes of consecutive characters are consecutive).
type Reader = fn(&str, &mut dyn FnMut(char, Range<usize>));

/// What `reader` reads of `text`; `None` when it reads `text` as written (nothing to find there that [`found_in`]
/// did not). No reading is longer than its text (each reads what it reads in as many bytes or fewer), so it is
/// allocated once.
fn reading(text: &str, reader: Reader) -> Option<String> {
    let mut read = String::with_capacity(text.len());
    let mut changed = false;
    reader(text, &mut |c, from| {
        changed |= text.get(from.clone()).and_then(|s| s.chars().next()) != Some(c)
            || from.len() != c.len_utf8();
        read.push(c);
    });
    changed.then_some(read)
}

/// The bytes of `text` that `within` (ranges of what `reader` reads of it, on its characters) were read from, added to
/// `into`: `reader` walked again, each character `within` covers adding the bytes it was read from, one range with
/// those before them where `within`'s are. Linear in `text`, and it holds no table.
fn origins(text: &str, reader: Reader, within: &Covered, into: &mut Covered) {
    if within.is_empty() {
        return;
    }
    let mut at = 0;
    reader(text, &mut |c, from| {
        if within.covers(at) {
            into.add_joined(from, within.joins(at));
        }
        at += c.len_utf8();
    });
}

/// The percent-escape (`%` and two hex digits) at byte `at` of `text`: the byte it names.
fn percent_escape(text: &str, at: usize) -> Option<u8> {
    let bytes = text.as_bytes();
    let hex = bytes.get(at + 1..at + 3)?;
    (bytes[at] == b'%' && hex.iter().all(u8::is_ascii_hexdigit))
        .then(|| u8::from_str_radix(&text[at + 1..at + 3], 16).ok())
        .flatten()
}

/// [`Reader`]: `text` with each run of percent-escapes decoded as one byte string (a character may take several) and
/// read as UTF-8; a part that is no UTF-8 reads as U+FFFD (no letter, so a key after it starts a token), as a URL
/// reader shows it. Every other character is read as written.
fn percent_escapes(text: &str, emit: &mut dyn FnMut(char, Range<usize>)) {
    let mut at = 0;
    while at < text.len() {
        let run = at;
        let mut bytes = Vec::new();
        while let Some(byte) = percent_escape(text, at) {
            bytes.push(byte);
            at += 3;
        }
        // Byte `n` of the run was written at `run + 3 * n`.
        let mut n = 0;
        for chunk in bytes.utf8_chunks() {
            for c in chunk.valid().chars() {
                emit(c, run + 3 * n..run + 3 * (n + c.len_utf8()));
                n += c.len_utf8();
            }
            let invalid = chunk.invalid().len();
            if invalid > 0 {
                emit(
                    char::REPLACEMENT_CHARACTER,
                    run + 3 * n..run + 3 * (n + invalid),
                );
                n += invalid;
            }
        }
        if let Some(c) = text[at..].chars().next() {
            emit(c, at..at + c.len_utf8());
            at += c.len_utf8();
        }
    }
}

/// [`Reader`]: `text` with each escape read as one tab, which starts no token and, as the url crate strips it, ends
/// no user information; every other character as written. The forms read, and no other:
/// - a run of backslashes (an escape escaped again, `\\t`, is one) and what it names after it: `u{` and 1 to 6 hex
///   digits and `}` (Rust's, the data door's), `u` and 4 hex digits (JSON's, serde_json's, toml's, YAML's, any case),
///   `U` and 8 hex digits (Python's, TOML's, YAML's), `x` and 2 hex digits (Rust's, bstr's, C's), 1 to 3 octal digits
///   (C's, git's quoted paths: `\033`, `\342\200\256`), or else any one character (a named escape, `\t \n \r \0 \e
///   \" \' \/`, YAML's `\L \N \P \_`, an unknown letter, a space); a backslash at the end, or before a `^` or a control
///   character (raw: an escape's name is written), is a run alone;
/// - caret notation: `^` and one of `@`, `A`-`Z`, `[`, `]`, `_` or `?` (`^I`, `^[`).
///
/// Where two forms overlap, the later one is read (D-29(2)): a `^` before a backslash or another `^` is read as itself,
/// and a backslash before a `^` names nothing after it, so `^\tghp_…`, `^^Ighp_…` and `\^Ighp_…` each read the escape
/// that ends where the key starts. The earlier reading of each (`^\`, U+001C's caret notation, then a key; `^^`, U+001E's,
/// then a key; an escaped `\^` then a key) needs no escape read: a `^` and a backslash start no token, so the text as
/// written shows that key ([`credentials`] reads it first).
///
/// Each look ahead is bounded (a braced escape looks at most 7 bytes past its `{`), so the walk is linear.
fn escapes(text: &str, emit: &mut dyn FnMut(char, Range<usize>)) {
    escapes_read(text, emit, |_, _, _| 0);
}

/// [`Reader`]: [`escapes`], and each terminal escape with what introduces it (written raw, or as an escape that names
/// ESC, DCS, CSI or OSC: `\u{1b}[`, `\x1b[`, `\033[`, `\e[`, `^[[`, `\u{9b}`) read as one tab, the whole of it.
fn sequences(text: &str, emit: &mut dyn FnMut(char, Range<usize>)) {
    escapes_read(text, emit, |text, at, code| {
        terminal_escape(text, at, code, false)
    });
}

/// [`Reader`]: [`sequences`], each terminal escape read up to its final byte and not past it: the text may have been
/// cut there, and the byte that would end it is the key's own first letter (`\u{1b}[1ghp_…`).
fn cut_sequences(text: &str, emit: &mut dyn FnMut(char, Range<usize>)) {
    escapes_read(text, emit, |text, at, code| {
        terminal_escape(text, at, code, true)
    });
}

/// [`escapes`], what follows an escape's or a raw character's code read with it as far as `more` says (0: no further).
fn escapes_read(
    text: &str,
    emit: &mut dyn FnMut(char, Range<usize>),
    more: impl Fn(&str, usize, u32) -> usize,
) {
    let mut at = 0;
    while at < text.len() {
        let start = at;
        let (code, len) = character(text, at);
        at += len;
        let after = code.map_or(0, |code| more(text, at, code));
        at += after;
        match text[start..].chars().next() {
            // Nothing read as an escape: the character as written.
            Some(c) if after == 0 && len == c.len_utf8() && c != '\\' => emit(c, start..at),
            _ => emit('\t', start..at),
        }
    }
}

/// ESC, and the C1 characters that start a terminal escape as ESC and a letter do: DCS (ESC `P`), CSI (ESC `[`) and OSC
/// (ESC `]`).
const ESC: u32 = 0x1b;
const DCS: u32 = 0x90;
const CSI: u32 = 0x9b;
const OSC: u32 = 0x9d;

/// The character written at byte `at` of `text`, raw or as an escape [`escapes`] names, by its code (`None` for an
/// escape that names none this reads: an unknown letter, a backslash alone), and how many bytes write it.
fn character(text: &str, at: usize) -> (Option<u32>, usize) {
    let bytes = text.as_bytes();
    match bytes[at] {
        b'\\' => {
            let run = bytes[at..].iter().take_while(|&&b| b == b'\\').count();
            let name = at + run;
            if bytes.get(name) == Some(&b'^') {
                return (None, run);
            }
            let named = named(text, name);
            (code_named(&text[name..name + named]), run + named)
        }
        b'^' => match bytes.get(at + 1) {
            Some(&c @ (b'@'..=b'[' | b']' | b'_' | b'?')) => (Some(u32::from(c ^ 0x40)), 2),
            _ => (Some(u32::from(b'^')), 1),
        },
        _ => {
            let c = text[at..].chars().next().expect("a character starts here");
            (Some(u32::from(c)), c.len_utf8())
        }
    }
}

/// The character an escape's name (what follows its backslashes, [`named`]) writes: a C0 one by its letter (C's, and
/// `e` or `E` for ESC), or any by its code: `u{…}`, `u…`, `U…`, `x…` or octal digits.
fn code_named(name: &str) -> Option<u32> {
    let hex = |digits: &str| u32::from_str_radix(digits, 16).ok();
    match (name.as_bytes().first()?, name.len()) {
        (b'a', 1) => Some(0x07),
        (b'b', 1) => Some(0x08),
        (b't', 1) => Some(0x09),
        (b'n', 1) => Some(0x0a),
        (b'v', 1) => Some(0x0b),
        (b'f', 1) => Some(0x0c),
        (b'r', 1) => Some(0x0d),
        (b'e' | b'E', 1) => Some(ESC),
        (b'u', _) if name.starts_with("u{") => hex(name.get(2..name.len() - 1)?),
        (b'u' | b'U' | b'x', 2..) => hex(&name[1..]),
        (b'0'..=b'7', _) => u32::from_str_radix(name, 8).ok(),
        _ => None,
    }
}

/// How many bytes from `at` of `text` the terminal escape `introducer` starts takes, 0 when it starts none or none ends
/// there. A terminal reads the whole of it and shows none of it, so a key right after it is shown whole:
/// - ESC, then intermediate bytes (space-`/`) and one final byte (`0`-`~`): ECMA-35's, `ESC ( B`, `ESC 7`, `ESC c`,
///   `ESC # 8`, `ESC N`;
/// - a control sequence (ECMA-48 5.4), ESC `[` or CSI, then parameter and intermediate bytes (space-`?`) and one final
///   byte (`@`-`~`); a DCS's (ESC `P`) and an OSC's (ESC `]`) start as it does. The Linux console's are read too: `[` as
///   the final byte takes one more character (a function key, `ESC [ [ A`), and an OSC's `P` up to seven hex digits
///   (a palette entry, which nothing ends).
///
/// A C0 character inside one (but CAN, SUB and ESC, which end it) or DEL is acted on, or dropped, and the sequence goes
/// on (`ESC [ 2 BEL J`). `cut`: read up to the final byte and not past it.
///
/// Each character is read as [`character`] reads it, so a sequence is found in every form its characters are written
/// in. The walk stops at the first character no sequence holds, which every introducer is, so the reading stays linear.
fn terminal_escape(text: &str, at: usize, introducer: u32, cut: bool) -> usize {
    // The end of the characters from `at` whose code `holds`, those a terminal acts on inside a sequence too.
    let run = |mut at: usize, holds: fn(u32) -> bool| {
        while at < text.len() {
            let (code, len) = character(text, at);
            let inside =
                |c: u32| holds(c) || c == 0x7f || (c < 0x20 && ![0x18, 0x1a, ESC].contains(&c));
            if !code.is_some_and(inside) {
                break;
            }
            at += len;
        }
        at
    };
    // The one character at `at`, when its code `ends` the sequence.
    let last = |at: usize, ends: fn(u32) -> bool| {
        (at < text.len())
            .then(|| character(text, at))
            .and_then(|(code, len)| code.filter(|&c| ends(c)).map(|code| (code, at + len)))
    };
    let mut end = at;
    let mut control = introducer;
    if introducer == ESC {
        end = run(at, |_| false);
        if let Some((code, next)) = last(end, |c| [0x50, 0x5b, 0x5d].contains(&c)) {
            (control, end) = (code + 0x40, next);
        } else {
            end = run(end, |c| (0x20..=0x2f).contains(&c));
            return match last(end, |c| (0x30..=0x7e).contains(&c)) {
                Some((_, next)) if !cut => next - at,
                _ if cut => end - at,
                _ => 0,
            };
        }
    }
    if ![DCS, CSI, OSC].contains(&control) {
        return 0;
    }
    let body = end;
    end = run(end, |c| (0x20..=0x3f).contains(&c));
    if cut {
        return end - at;
    }
    let Some((code, mut next)) = last(end, |c| (0x40..=0x7e).contains(&c)) else {
        return 0;
    };
    if end == body {
        match (control, code) {
            (CSI, 0x5b) => {
                next = last(next, |c| (0x20..=0x7e).contains(&c)).map_or(next, |(_, n)| n)
            }
            (OSC, 0x50) => {
                for _ in 0..7 {
                    let hex = |c| char::from_u32(c).is_some_and(|c| c.is_ascii_hexdigit());
                    match last(next, hex) {
                        Some((_, n)) => next = n,
                        None => break,
                    }
                }
            }
            _ => {}
        }
    }
    next - at
}

/// How many bytes the escape whose backslashes end at byte `at` of `text` names after them ([`escapes`]).
fn named(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let hex = |from: usize, count: usize| {
        bytes
            .get(from..from + count)
            .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
    };
    match bytes.get(at) {
        None => 0,
        Some(b'u') if bytes.get(at + 1) == Some(&b'{') => bytes[at + 2..(at + 9).min(bytes.len())]
            .iter()
            .position(|&b| b == b'}')
            .filter(|&n| (1..=6).contains(&n) && hex(at + 2, n))
            .map_or(1, |n| n + 3),
        Some(b'u') if hex(at + 1, 4) => 5,
        Some(b'U') if hex(at + 1, 8) => 9,
        Some(b'x') if hex(at + 1, 2) => 3,
        Some(b'0'..=b'7') => bytes[at..]
            .iter()
            .take(3)
            .take_while(|b| (b'0'..=b'7').contains(b))
            .count(),
        // A control character is itself, whatever stands before it: a string sequence ends in `ESC \`, and the escape
        // after it starts at its own ESC.
        Some(_) => text[at..]
            .chars()
            .next()
            .filter(|c| !c.is_control())
            .map_or(0, char::len_utf8),
    }
}

/// The byte ranges of the credentials in `text` as written, added to `found` (which holds none of `text`'s yet): the
/// user information of each `scheme://` authority (and of `text` itself when `authority`, a value that is one by its
/// place), then each known issuer's token.
fn found_in(text: &str, authority: bool, found: &mut Covered) {
    if authority && let Some(range) = user_information(text, 0) {
        found.add(range);
    }
    for (at, _) in text.match_indices("://") {
        // The scheme (RFC 3986 3.1: a letter, then letters, digits, `+`, `-` and `.`) is the longest part of the run of
        // those characters directly before `://` that starts with a letter: `+https`, `7https` and ` -https` hold the
        // scheme `https`, so a URL is read wherever it starts in a token. Read by character: the one before the run may
        // be wider than a byte.
        let scheme = text[..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            .filter(|(_, c)| c.is_ascii_alphabetic())
            .last();
        if scheme.is_some()
            && let Some(range) = user_information(text, at + "://".len())
        {
            found.add(range);
        }
    }
    // The tokens of each whole run of letters, digits, `_` and `-`.
    let mut run_start = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let in_run = c.is_ascii_alphanumeric() || c == '_' || c == '-';
        match (in_run, run_start) {
            (true, None) => run_start = Some(at),
            (false, Some(start)) => {
                tokens_in(&text[start..at], start, found);
                run_start = None;
            }
            _ => {}
        }
    }
}

/// The tokens of `run` (a whole run of letters, digits, `_` and `-`, at byte `at` of its text), added to `found`: the
/// run itself in an issuer's format, or each one of a fixed format in it, from the run's start or a joiner to the run's
/// end or a joiner. None that starts inside a user information: `found` holds only those yet, and no token starts
/// inside another. Each joiner is read once and a fixed format looks a bounded number of bytes ahead, so it is linear.
fn tokens_in(run: &str, at: usize, found: &mut Covered) {
    if is_a_token(run) {
        if !found.covers(at) {
            found.add(at..at + run.len());
        }
        return;
    }
    let mut start = 0;
    while start < run.len() {
        if let Some(len) = fixed(&run[start..]) {
            if !found.covers(at + start) {
                found.add(at + start..at + start + len);
            }
            start += len;
        }
        start += run[start..]
            .find(JOINERS)
            .map_or(run.len() - start, |joiner| joiner + 1);
    }
}

/// The user information of the authority starting at byte `start` of `text`: up to the LAST `@` before the authority
/// ends (a `/`, `?`, `#`, a space or a quote), as a URL parser reads it (RFC 3986 3.2.1: a password may hold an `@`).
/// A character the display door escapes ends nothing (D-26(3)): the url crate (WHATWG URL) strips a tab, a line feed
/// and a carriage return before it reads a URL, so `https://bob:<LF>LEAKPW@host` holds the user `bob` and the password
/// `LEAKPW`, and it reads a vertical tab, a form feed, U+0085, U+2028 and U+2029 into the user information; escaped,
/// none of them is whitespace, so the mask on the raw text reads past them as the mask on the escaped text does, and
/// masking what an escape wrote finds nothing more. It counts when it holds a password (`user:pass`, the password not
/// empty once what the url crate strips is gone) or is a token itself (a `git@` user is none).
///
/// A line feed ends nothing in a file's text either (D-27(3), the safe side): `see http://localhost:8080` on one line
/// and `ops@example.com` on the next read as one authority, so the mask writes `see http://‹masked›@example.com`, the
/// host and the line break gone, rather than tell a URL the url crate would read across lines from two lines.
/// Intended; pinned by `remedy/masked.rs`.
fn user_information(text: &str, start: usize) -> Option<Range<usize>> {
    let end = text[start..]
        .find(|c: char| {
            matches!(c, '/' | '?' | '#') || (ends_a_word(c) && !crate::remedy::is_unprintable(c))
        })
        .map_or(text.len(), |n| start + n);
    let last = start + text[start..end].rfind('@')?;
    let user = &text[start..last];
    let password = user
        .split_once(':')
        .is_some_and(|(_, password)| password.chars().any(|c| !stripped(c)));
    (user.chars().any(|c| !stripped(c)) && (password || looks_like_a_token(user)))
        .then_some(start..last)
}

/// Whether the url crate strips `c` wherever it stands in a URL: an ASCII tab, line feed or carriage return.
fn stripped(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r')
}

/// Whether `c` ends a word of a message or a value: a space, a quote or an angle bracket.
fn ends_a_word(c: char) -> bool {
    matches!(c, '"' | '\'' | '`' | '<' | '>') || c.is_whitespace()
}

/// Whether `run` (a whole run of letters, digits, `_` and `-`) is a known issuer's token.
fn is_a_token(run: &str) -> bool {
    fixed(run) == Some(run.len())
        || FORMATS
            .iter()
            .any(|(prefix, body)| run.strip_prefix(prefix).is_some_and(body))
}

/// How many bytes of `run` (letters, digits, `_` and `-`) the token of a fixed format it starts with takes, when the
/// run or a joiner ends it there; `None` when it starts with none. GitLab's own body holds joiners and has no fixed
/// length, so nothing says where one ends: it takes all of the run.
fn fixed(run: &str) -> Option<usize> {
    let (prefix, least) = GITLAB;
    if let Some(body) = run.strip_prefix(prefix) {
        return (body.len() >= least).then_some(run.len());
    }
    FIXED.iter().find_map(|(prefix, length, of)| {
        let body = run.strip_prefix(prefix)?.as_bytes();
        let ended = matches!(body.get(*length), None | Some(b'-' | b'_'));
        (ended && body.get(..*length)?.iter().all(of)).then_some(prefix.len() + length)
    })
}

/// Slack's body: a numeric id ended by `-`, then letters, digits and `-`, eight or more characters in all.
fn slack(body: &str) -> bool {
    let id = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    body.len() >= 8
        && id > 0
        && body[id..].starts_with('-')
        && body.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The families of `sk-` keys whose random body follows a family word: OpenAI's project, service-account, admin and
/// `None` keys, Anthropic's, and OpenRouter's. The one place a hyphenated `sk-` prefix is a key's.
const SECRET_KEY_FAMILIES: &[&str] = &["proj-", "svcacct-", "admin-", "None-", "ant-", "or-v1-"];

/// The fewest characters of the body that follows a family word: an issuer writes a long one (OpenAI's `proj-`
/// about 150, Anthropic's `ant-api03-` about 100, OpenRouter's 64).
const FAMILY_BODY: usize = 32;

/// The fewest characters of a bare `sk-` key's body: the shortest an issuer writes is LiteLLM's
/// `token_urlsafe(16)`, 22.
const BARE_BODY: usize = 20;

/// What joins the words of a phrase: `-` and `_`.
const JOINERS: [char; 2] = ['-', '_'];

/// A secret key's body after `sk-`, by either of two readings: a family word ([`SECRET_KEY_FAMILIES`]) and 32 or more
/// characters that are no phrase ([`phrase`]), or, whatever word it starts with, 20 or more that are no phrase (a bare
/// key's random body can start with `ant-` or `proj-`). A random body of a real key is never words: the chance is
/// pinned per family in `credential_shape/sampled.rs`. So `Fraud-Model-2024-Q3-v1`, `Release_Notes_2024_Q3_Final`
/// or, after a family word, `admin-Dashboard-Release-Notes-2024-Q3-Final` and
/// `proj-Quarterly_Roadmap_Review_2024_Q3_Notes` are words, and `pUcvUHI2TNjrIO_NemOX6G` and
/// `ant-TTti5OO-Wgx3YvCnErV2lNbTjlsi` are keys.
fn secret_key(body: &str) -> bool {
    let family = SECRET_KEY_FAMILIES
        .iter()
        .find_map(|family| body.strip_prefix(family))
        .is_some_and(|random| random.len() >= FAMILY_BODY && !phrase(random));
    family || (body.len() >= BARE_BODY && !phrase(body))
}

/// Whether `body` is a phrase: two or more segments joined by `-` or `_`, every one of them [`a_word`].
fn phrase(body: &str) -> bool {
    body.contains(JOINERS) && body.split(JOINERS).all(a_word)
}

/// Whether `segment` is shaped like a word: `Word`, `word`, `WORD`, all digits, or a tag (one letter and one or two
/// digits: `Q3`, `v2`, `v10`).
fn a_word(segment: &str) -> bool {
    let all = |text: &[u8], class: fn(&u8) -> bool| !text.is_empty() && text.iter().all(class);
    let bytes = segment.as_bytes();
    let Some((first, rest)) = bytes.split_first() else {
        return false;
    };
    all(bytes, u8::is_ascii_lowercase)
        || all(bytes, u8::is_ascii_uppercase)
        || all(bytes, u8::is_ascii_digit)
        || (first.is_ascii_uppercase() && all(rest, u8::is_ascii_lowercase))
        || (first.is_ascii_alphabetic() && rest.len() <= 2 && all(rest, u8::is_ascii_digit))
}

/// Whether a URL's user name (with no password) looks like a token: a known issuer's, or twenty or more letters,
/// digits, `_` and `-` mixing letters and digits (a `git@` user is none).
fn looks_like_a_token(user: &str) -> bool {
    let user: String = user.chars().filter(|&c| !stripped(c)).collect();
    let user = user.trim();
    is_a_token(user)
        || (user.len() >= 20
            && user
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && user.chars().any(|c| c.is_ascii_digit())
            && user.chars().any(|c| c.is_ascii_alphabetic()))
}

#[cfg(test)]
mod escaped;
#[cfg(test)]
mod sampled;
#[cfg(test)]
mod tests;
