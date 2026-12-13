//! Text whose shape is a credential, whatever key holds it (ADR 0230): the user information of a URL's authority
//! (`https://user:pass@host`, or a user name alone that looks like a token), and a token of a known issuer in its real
//! format (`ghp_…`, `github_pat_…`, `glpat-…`, Slack's `xoxb-…`, `sk-…`, `AKIA…`). A snippet of `specforge.json` masks
//! such a value even where the schema or an extension declares its member, and a message or a row that repeats a value
//! of `specforge.json` shows it [`redacted`]. Text a `.spec` file wrote is never redacted: its own snippet shows it whole.
//!
//! Each shape is precise, so a value that only resembles one is shown whole: user information exists only inside a
//! `scheme://` authority (RFC 3986), so `npm:x@1`, `cov:js:@scope/…`, `image:tag@sha256:…` and `mailto:` hold none; and a
//! token is a whole run of letters, digits, `_` and `-` in its issuer's documented length and characters, so
//! `xoxo-hugs`, `sk-learn-pipeline` and `sk-admin-Dashboard-v2-Final` are words. A URL is read wherever it starts in a
//! token (`+https://…`), and a credential behind a percent-escape (`%E2%80%AEsk-…`, as the `url` crate writes a
//! registry address) is found in the decoded text.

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

/// What a masked part of a value is written as in a message.
const REDACTED: &str = "****";

/// Whether `text` holds a credential: a URL's user information or a known issuer's token.
pub fn holds_a_credential(text: &str) -> bool {
    !credentials(text, false).is_empty()
}

/// `text` with each credential it holds written as `****`: a URL keeps its scheme and host (`https://****@host`), a
/// token is replaced whole. The text itself when it holds none. The form of a value of `specforge.json` where a
/// message or a row repeats it.
pub fn redacted(text: &str) -> Cow<'_, str> {
    masked(text, credentials(text, false))
}

/// A value of `specforge.json` as a message, a row or a log line shows it: [`redacted`] on its raw text, then written
/// printable ([`crate::remedy::printable`]: one line, each control, bidirectional and C1 character escaped). The order
/// is the point (D-19): escaped first, the `n` of a `\n` or the `t` of a `\t` joins the letters after it, so a
/// credential right after one starts no token and would be shown whole. A text that joins several values is built from
/// their raw text and shown through this once; a diagnostic's text is escaped as it is set, so it is built from this.
pub fn redacted_printable(text: &str) -> String {
    crate::remedy::printable(&redacted(text)).into_owned()
}

/// [`redacted`] for a value that is an authority by its place (a host of `effects.http.hosts`): its user information
/// is masked with no scheme written (`u:p1@p2@h` is `****@h`).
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
        out.push_str(REDACTED);
        at = range.end;
    }
    out.push_str(&text[at..]);
    Cow::Owned(out)
}

/// `value` with each string it holds, and each object key, [`redacted`]: a value of `specforge.json` as a listing or
/// a hover echoes it to a person or an agent, so every surface that shows the value shows the same masked text. What
/// the host hands an extension stays the value itself.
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
/// those found in its percent-decoded form, each widened to the escapes it was decoded from. A URL the `url` crate
/// wrote (a registry address) percent-encodes a control, a bidirectional character, a space or a letter wider than a
/// byte, so a key right after one (`p%E2%80%AEsk-…`) starts no token as written, and does once decoded (D-20(1)).
fn credentials(text: &str, authority: bool) -> Vec<Range<usize>> {
    let mut found = found_in(text, authority);
    let Some((decoded, origin)) = percent_decoded(text) else {
        return found;
    };
    found.extend(
        found_in(&decoded, authority)
            .into_iter()
            .map(|range| origin[range.start].start..origin[range.end - 1].end),
    );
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
/// It counts when it holds a password (`user:pass`, the password non-empty) or is a token itself (a `git@` user is
/// none).
fn user_information(text: &str, start: usize) -> Option<Range<usize>> {
    let end = text[start..]
        .find(|c: char| matches!(c, '/' | '?' | '#') || ends_a_word(c))
        .map_or(text.len(), |n| start + n);
    let last = start + text[start..end].rfind('@')?;
    let user = &text[start..last];
    let password = user
        .split_once(':')
        .is_some_and(|(_, password)| !password.is_empty());
    (!user.is_empty() && (password || looks_like_a_token(user))).then_some(start..last)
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

/// The families of `sk-` keys whose random body follows a family word and may hold `-` and `_`: OpenAI's project,
/// service-account, admin and `None` keys, Anthropic's, and OpenRouter's. The one place a hyphenated `sk-` prefix is
/// a key's.
const SECRET_KEY_FAMILIES: &[&str] = &["proj-", "svcacct-", "admin-", "None-", "ant-", "or-v1-"];

/// The fewest characters of the random body that follows a family word: an issuer writes a long one (OpenAI's
/// `proj-` about 150, Anthropic's `ant-api03-` about 100), and words joined by `-` are shorter.
const FAMILY_BODY: usize = 32;

/// The fewest characters of the longest run without `-` or `_` in that body: a key's body is random, so it holds a
/// long unbroken run, and a phrase joined by `-` or `_` (`Dashboard-Release-Notes-2024-Q3-Final`,
/// `Quarterly_Roadmap_Review_2024_Q3_Notes`) holds none.
const FAMILY_RUN: usize = 16;

/// What breaks a run of a key's body: the joiners of words, `-` and `_`.
const JOINERS: [char; 2] = ['-', '_'];

/// A secret key's body after `sk-`, in one of its issuers' families: a family word ([`SECRET_KEY_FAMILIES`]) and a
/// random body of 32 or more of the issuer's characters mixing upper-case and lower-case letters and digits that holds
/// one unbroken run without `-` or `_` of 16 or more, or OpenRouter's `or-v1-` and 64 hex digits; with no family word,
/// a random body that is one unbroken token (no `-` or `_`), or one token of 32 or more letters and digits holding a
/// digit (DeepSeek's 32 hex digits, OpenAI's legacy 48). Words joined by `-` or `_`, such as `learn-pipeline`,
/// `Fraud-Model-2024-Q3-v1`, `Release_Notes_2024_Q3_Final` or, after a family word, `admin-Dashboard-v2-Final`,
/// `admin-Dashboard-Release-Notes-2024-Q3-Final` and `proj-Quarterly_Roadmap_Review_2024_Q3_Notes`, are none of them.
fn secret_key(body: &str) -> bool {
    let random = SECRET_KEY_FAMILIES
        .iter()
        .find_map(|family| body.strip_prefix(family));
    match random {
        Some(random) => {
            (random.len() >= FAMILY_BODY
                && mixed(random)
                && random.split(JOINERS).any(|run| run.len() >= FAMILY_RUN))
                || (body.starts_with("or-v1-")
                    && random.len() == 64
                    && random.chars().all(|c| c.is_ascii_hexdigit()))
        }
        None => {
            (mixed(body) && !body.contains(JOINERS))
                || (body.len() >= 32
                    && body.chars().all(|c| c.is_ascii_alphanumeric())
                    && body.chars().any(|c| c.is_ascii_digit()))
        }
    }
}

/// A random body: 20 or more letters, digits, `_` and `-` mixing upper-case and lower-case letters and digits.
fn mixed(body: &str) -> bool {
    body.len() >= 20
        && body.chars().any(|c| c.is_ascii_uppercase())
        && body.chars().any(|c| c.is_ascii_lowercase())
        && body.chars().any(|c| c.is_ascii_digit())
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
mod tests;
