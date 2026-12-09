//! Text whose shape is a credential, whatever key holds it (ADR 0230): a URL's user name and password
//! (`https://user:pass@host`, or a user name alone that looks like a token), and a token of a known issuer
//! (`ghp_…`, `github_pat_…`, `glpat-…`, `xoxb-…`, `sk-…`, `AKIA…`). A snippet of `specforge.json` masks such a value
//! even where the schema or an extension declares its member, and a message that repeats a written URL or value
//! shows it [`redacted`].

use std::borrow::Cow;
use std::ops::Range;

/// The prefixes a known issuer's token starts with, and how many token characters at least follow it.
const PREFIXES: &[(&str, usize)] = &[
    ("ghp_", 16),
    ("gho_", 16),
    ("ghu_", 16),
    ("ghs_", 16),
    ("ghr_", 16),
    ("github_pat_", 16),
    ("glpat-", 16),
    ("xoxb-", 8),
    ("xoxp-", 8),
    ("xoxa-", 8),
    ("sk-", 16),
];

/// What a masked part of a value is written as in a message.
const REDACTED: &str = "****";

/// Whether `text` holds a credential: a URL's user information or a known issuer's token.
pub fn holds_a_credential(text: &str) -> bool {
    !credentials(text).is_empty()
}

/// `text` with each credential it holds written as `****`: a URL keeps its scheme and host (`https://****@host`), a
/// token is replaced whole. The text itself when it holds none.
pub fn redacted(text: &str) -> Cow<'_, str> {
    let found = credentials(text);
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

/// The byte ranges of the credentials in `text`, in order and disjoint: each URL's user information (before its
/// `@`), each known issuer's token, and each AWS access key id (`AKIA`/`ASIA` and sixteen upper-case letters or
/// digits).
fn credentials(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    // A URL's user information, its scheme written or not: what stands before an `@` back to the start of the
    // authority (a `/`, a space, a quote), when it holds a password (`user:pass`) or is a token itself.
    for (at, _) in text.match_indices('@') {
        let start = text[..at]
            .rfind(|c: char| {
                matches!(c, '/' | '"' | '\'' | '<' | '(' | ',' | '@') || c.is_whitespace()
            })
            .map_or(0, |n| n + 1);
        let user = &text[start..at];
        if !user.is_empty() && (user.contains(':') || looks_like_a_token(user)) {
            found.push(start..at);
        }
    }
    // A token: a maximal run of letters, digits, `_` and `-`.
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
    found
}

/// Whether `run` (letters, digits, `_`, `-`) is a known issuer's token or an AWS access key id.
fn is_a_token(run: &str) -> bool {
    PREFIXES.iter().any(|(prefix, rest)| {
        run.strip_prefix(prefix)
            .is_some_and(|tail| tail.len() >= *rest)
    }) || ["AKIA", "ASIA"].iter().any(|prefix| {
        run.strip_prefix(prefix).is_some_and(|tail| {
            tail.len() == 16
                && tail
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        })
    })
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
mod tests {
    use super::*;

    #[test]
    fn a_url_s_user_information_and_a_known_token_are_credentials() {
        for text in [
            "https://bob:LEAK_REGPASS@reg.example",
            "https://u:p@h.example/x",
            "u:LEAK_HOSTPW@h.example",
            "https://ghp_0123456789abcdefABCD@github.com/x",
            "ghp_LEAKTOKENVALUE0123456789",
            "token github_pat_11ABCDEFG0123456789_abcdef",
            "glpat-LEAKGITLAB0123456789",
            "xoxb-123456789-abc",
            "sk-proj-0123456789abcdefgh",
            "AKIAIOSFODNN7EXAMPLE",
        ] {
            assert!(holds_a_credential(text), "{text}");
            assert!(redacted(text).contains(REDACTED), "{text}");
        }
        assert_eq!(
            redacted("https://bob:pw@reg.example/v1"),
            "https://****@reg.example/v1"
        );
        assert_eq!(redacted("x ghp_0123456789abcdefXYZ y"), "x **** y");
    }

    #[test]
    fn a_plain_value_is_none() {
        for text in [
            "https://reg.example/v1",
            "ssh://git@github.com/acme/x",
            "git@github.com:acme/x",
            "a.example",
            "task-list",
            "sk-learn",
            "AKIA",
            "main",
        ] {
            assert!(!holds_a_credential(text), "{text}");
            assert!(matches!(redacted(text), Cow::Borrowed(_)), "{text}");
        }
    }
}
