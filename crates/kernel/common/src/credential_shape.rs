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
//! when every segment between `-` and `_` is a word). A URL is read wherever it starts in a
//! token (`+https://…`), and a credential behind a percent-escape (`%E2%80%AEsk-…`, as the `url` crate writes a
//! registry address) is found in the decoded text; one behind a backslash escape another writer made (`\tghp_…`, by
//! Rust's Debug, serde_json or a guest) is found with the escape read as a boundary, so masking what any escape wrote
//! finds every key the raw text held (D-27(2)).

use std::borrow::Cow;
use std::ops::Range;

/// Whether what follows an issuer's prefix in a run is a body the issuer writes.
type Body = fn(&str) -> bool;

/// Each known issuer's token: the prefix it starts with, and whether what follows the prefix is a body the issuer
/// writes. A token is a whole run of letters, digits, `_` and `-`, so the body is all of the run after its prefix.
const FORMATS: &[(&str, Body)] = &[
    // GitHub: a classic token (personal, OAuth, user-to-server, server-to-server, refresh) is its prefix and 36
    // base62 characters (30 random and a 6-character checksum).
    ("ghp_", github_classic),
    ("gho_", github_classic),
    ("ghu_", github_classic),
    ("ghs_", github_classic),
    ("ghr_", github_classic),
    // GitHub: a fine-grained personal access token is `github_pat_` and 82 letters, digits and `_`.
    ("github_pat_", github_fine_grained),
    // GitLab: a personal access token is `glpat-` and 20 or more letters, digits, `_` and `-`.
    ("glpat-", gitlab),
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
    // AWS: an access key id is `AKIA` (long-term) or `ASIA` (temporary) and 16 upper-case letters or digits.
    ("AKIA", aws_key_id),
    ("ASIA", aws_key_id),
];

/// What a masked part of a value is written as in a message: what a reply hands a model or a person for a credential,
/// so a write that would put it in a file is refused (MCP, E125).
pub const MASK: &str = "****";

/// Whether `text` holds a credential: a URL's user information or a known issuer's token.
pub fn holds_a_credential(text: &str) -> bool {
    !credentials(text, false).is_empty()
}

/// `text` with each credential it holds written as `****`: a URL keeps its scheme and host (`https://****@host`), a
/// token is replaced whole. The text itself when it holds none. The single mask: private to this crate (D-24), and
/// the first step of every escape ([`crate::remedy::printable`] and its family, D-25), so outside this crate text
/// is masked only by being escaped.
pub(crate) fn redacted(text: &str) -> Cow<'_, str> {
    masked(text, credentials(text, false))
}

/// [`redacted`] `text`, and where its byte `at` lands in what that writes: moved by each credential that ends at or
/// before it; one inside a credential lands as far into its `****` as it was into the credential, at most its end.
pub(crate) fn redacted_at(text: &str, at: usize) -> (Cow<'_, str>, usize) {
    let found = credentials(text, false);
    let mut moved = at;
    for range in &found {
        if range.end <= at {
            moved = moved + MASK.len() - range.len();
        } else if range.start < at {
            let into = at - range.start;
            moved = moved + into.min(MASK.len()) - into;
        }
    }
    (masked(text, found), moved)
}

/// [`redacted`] for a value that is an authority by its place (a host of `effects.http.hosts`): its user information
/// is masked with no scheme written (`u:p1@p2@h` is `****@h`). Its raw text masked and kept raw, for a message that
/// quotes it and then goes through the door whole; it takes text, which an [`crate::remedy::Escaped`] is not.
pub fn redacted_authority(text: &str) -> Cow<'_, str> {
    masked(text, credentials(text, true))
}

/// `text` with each of `found` (in order, disjoint) written as `****`.
fn masked(text: &str, found: Vec<Range<usize>>) -> Cow<'_, str> {
    if found.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for range in found {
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

/// The byte ranges of the credentials in `text`, in order and disjoint: those [`found_in`] the text as written, those
/// found in its percent-decoded form, and those found with each backslash escape read as a boundary, each widened to
/// the bytes it was read from. A URL the `url` crate wrote (a registry address) percent-encodes a control, a
/// bidirectional character, a space or a letter wider than a byte, so a key right after one (`p%E2%80%AEsk-…`) starts
/// no token as written, and does once decoded (D-20(1)). An escape another writer made (Rust's Debug, `escape_debug`,
/// serde_json, a guest's message) joins its letters to a key after it (`\tghp_…`), so that key starts no token as
/// written, and does once the escape is a boundary (D-27(2)).
fn credentials(text: &str, authority: bool) -> Vec<Range<usize>> {
    let mut found = found_in(text, authority);
    for (read, origin) in [percent_decoded(text), escapes_as_boundaries(text)]
        .into_iter()
        .flatten()
    {
        found.extend(
            found_in(&read, authority)
                .into_iter()
                .map(|range| origin[range.start].start..origin[range.end - 1].end),
        );
    }
    found.sort_by_key(|r| r.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(found.len());
    for range in found {
        match merged.last_mut() {
            Some(last) if range.start < last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// `text` with each percent-escape (`%` and two hex digits) decoded, and for each byte of the result the byte range of
/// `text` it came from; `None` when `text` holds no escape. A run of escapes that is no UTF-8 is decoded as U+FFFD
/// (no letter, so a key after it starts a token), as a URL reader shows it.
fn percent_decoded(text: &str) -> Option<(String, Vec<Range<usize>>)> {
    let escape_at = |at: usize| {
        let bytes = text.as_bytes();
        (bytes.get(at) == Some(&b'%')
            && bytes.get(at + 1).is_some_and(u8::is_ascii_hexdigit)
            && bytes.get(at + 2).is_some_and(u8::is_ascii_hexdigit))
        .then(|| u8::from_str_radix(&text[at + 1..at + 3], 16).ok())
        .flatten()
    };
    if !(0..text.len()).any(|at| escape_at(at).is_some()) {
        return None;
    }
    let mut decoded = String::with_capacity(text.len());
    let mut origin: Vec<Range<usize>> = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        // A run of escapes, decoded as one byte string: a character may take several.
        let mut bytes = Vec::new();
        let mut from = Vec::new();
        while let Some(byte) = escape_at(at) {
            bytes.push(byte);
            from.push(at..at + 3);
            at += 3;
        }
        let mut byte = 0;
        for chunk in bytes.utf8_chunks() {
            for c in chunk.valid().chars() {
                let width = c.len_utf8();
                decoded.push(c);
                origin.extend(from[byte..byte + width].iter().cloned());
                byte += width;
            }
            let invalid = chunk.invalid().len();
            if invalid > 0 {
                let span = from[byte].start..from[byte + invalid - 1].end;
                decoded.push(char::REPLACEMENT_CHARACTER);
                origin.extend(std::iter::repeat_n(
                    span,
                    char::REPLACEMENT_CHARACTER.len_utf8(),
                ));
                byte += invalid;
            }
        }
        if let Some(c) = text[at..].chars().next() {
            decoded.push(c);
            origin.extend(std::iter::repeat_n(at..at + c.len_utf8(), c.len_utf8()));
            at += c.len_utf8();
        }
    }
    Some((decoded, origin))
}

/// `text` with each backslash escape read as one boundary, and for each byte of the result the byte range of `text` it
/// came from; `None` when `text` holds no backslash. An escape is a run of backslashes (an escape escaped again,
/// `\\t`, is one too) and what the escape names after it: `\u{…}`, `\uXXXX`, `\xXX`, or one of `t n r 0 b f v a e " '
/// /` (Rust's, JSON's and C's); it reads as a tab, which starts no token and, as the url crate strips it, ends no
/// user information. The text as written is read too ([`credentials`]), so a reading that splits finds only more.
fn escapes_as_boundaries(text: &str) -> Option<(String, Vec<Range<usize>>)> {
    if !text.contains('\\') {
        return None;
    }
    let bytes = text.as_bytes();
    let hex = |from: usize, count: usize| {
        bytes
            .get(from..from + count)
            .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
    };
    let mut read = String::with_capacity(text.len());
    let mut origin: Vec<Range<usize>> = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        if bytes[at] != b'\\' {
            let c = text[at..].chars().next().expect("a character starts here");
            read.push(c);
            origin.extend(std::iter::repeat_n(at..at + c.len_utf8(), c.len_utf8()));
            at += c.len_utf8();
            continue;
        }
        let start = at;
        while bytes.get(at) == Some(&b'\\') {
            at += 1;
        }
        let braced = (bytes.get(at + 1) == Some(&b'{'))
            .then(|| text.get(at + 2..)?.find('}'))
            .flatten()
            .filter(|&n| (1..=6).contains(&n) && hex(at + 2, n));
        at += match (bytes.get(at), braced) {
            (Some(b'u'), Some(n)) => n + 3,
            (Some(b'u'), _) if hex(at + 1, 4) => 5,
            (Some(b'x'), _) if hex(at + 1, 2) => 3,
            (Some(named), _) if b"tnr0bfvae\"'/".contains(named) => 1,
            _ => 0,
        };
        read.push('\t');
        origin.push(start..at);
    }
    Some((read, origin))
}

/// The byte ranges of the credentials in `text` as written, in order and disjoint: the user information of each
/// `scheme://` authority (and of `text` itself when `authority`, a value that is one by its place), then each known
/// issuer's token.
fn found_in(text: &str, authority: bool) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    if authority {
        found.extend(user_information(text, 0));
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
        if scheme.is_some() {
            found.extend(user_information(text, at + "://".len()));
        }
    }
    // A token: a whole run of letters, digits, `_` and `-` (a token boundary on each side) in an issuer's format.
    let mut run_start = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let in_run = c.is_ascii_alphanumeric() || c == '_' || c == '-';
        match (in_run, run_start) {
            (true, None) => run_start = Some(at),
            (false, Some(start)) => {
                if is_a_token(&text[start..at]) && !found.iter().any(|r| r.contains(&start)) {
                    found.push(start..at);
                }
                run_start = None;
            }
            _ => {}
        }
    }
    found.sort_by_key(|r| r.start);
    found.dedup();
    found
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
/// and `ops@example.com` on the next read as one authority, so the mask writes `see http://****@example.com`, the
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
    FORMATS
        .iter()
        .any(|(prefix, body)| run.strip_prefix(prefix).is_some_and(body))
}

/// GitHub's classic body: 36 letters and digits.
fn github_classic(body: &str) -> bool {
    body.len() == 36 && body.chars().all(|c| c.is_ascii_alphanumeric())
}

/// GitHub's fine-grained body: 82 letters, digits and `_`.
fn github_fine_grained(body: &str) -> bool {
    body.len() == 82 && body.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// GitLab's body: 20 or more letters, digits, `_` and `-` (a run holds no other character).
fn gitlab(body: &str) -> bool {
    body.len() >= 20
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

/// An AWS access key id's body: 16 upper-case letters or digits.
fn aws_key_id(body: &str) -> bool {
    body.len() == 16
        && body
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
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
