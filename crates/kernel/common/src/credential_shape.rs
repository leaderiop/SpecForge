//! Text whose shape is a credential, whatever key holds it (ADR 0230): a URL's user name and password
//! (`https://user:pass@host`, or a user name alone that looks like a token), and a token of a known issuer
//! (`ghp_…`, `github_pat_…`, `glpat-…`, `xox?-…`, `xapp-…`, `sk-…`, `AKIA…`). A snippet of `specforge.json` masks such a
//! value even where the schema or an extension declares its member, and a message that repeats a written URL or value
//! shows it [`redacted`].

use std::borrow::Cow;
use std::ops::Range;

/// The prefixes a known issuer's token starts with, each a family where `?` stands for any lower-case letter, and how
/// many token characters at least follow it: never more than the issuer's shortest real token (the tests hold each
/// floor against the real format).
const PREFIXES: &[(&str, usize)] = &[
    // GitHub: 36 characters after a classic prefix, 82 after `github_pat_`.
    ("ghp_", 16),
    ("gho_", 16),
    ("ghu_", 16),
    ("ghs_", 16),
    ("ghr_", 16),
    ("github_pat_", 16),
    // GitLab: 20 characters after `glpat-`.
    ("glpat-", 16),
    // Slack: `xox` and the token type's letter (b, p, a, s, r, e, c, …), or an app-level `xapp-`, then ids and a secret.
    ("xox?-", 8),
    ("xapp-", 8),
    // OpenAI and Anthropic: 32 or more after `sk-`.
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

/// The byte ranges of the credentials in `text`, in order and disjoint: each URL's user information (before the last
/// `@` of its authority), each known issuer's token, and each AWS access key id (`AKIA`/`ASIA` and sixteen upper-case letters or
/// digits).
fn credentials(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    // A URL's user information, its scheme written or not: from the start of the authority (after a `/`, a space or a
    // quote) to the LAST `@` before the authority ends (a `/`, `?`, `#`, a space or a quote), as a URL parser reads it
    // (RFC 3986): a password may hold an `@`. It counts when it holds a password (`user:pass`) or is a token itself.
    let mut from = 0;
    while let Some(first) = text[from..].find('@').map(|n| from + n) {
        // The previous authority's end bounds this one's start: what follows a host is never user information.
        let start = text[from..first]
            .rfind(|c: char| c == '/' || ends_a_word(c))
            .map_or(from, |n| from + n + 1);
        let end = text[first..]
            .find(|c: char| matches!(c, '/' | '?' | '#') || ends_a_word(c))
            .map_or(text.len(), |n| first + n);
        let last = text[first..end].rfind('@').map_or(first, |n| first + n);
        let user = &text[start..last];
        // A password after the `:`: `cov:@src/a.rs` (an id with a scheme and nothing after it) holds none.
        let password = user
            .split_once(':')
            .is_some_and(|(_, password)| !password.is_empty());
        if !user.is_empty() && (password || looks_like_a_token(user)) {
            found.push(start..last);
        }
        from = end;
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

/// Whether `c` ends a word of a message or a value: a space, a quote or an angle bracket.
fn ends_a_word(c: char) -> bool {
    matches!(c, '"' | '\'' | '`' | '<' | '>') || c.is_whitespace()
}

/// Whether `run` (letters, digits, `_`, `-`) is a known issuer's token or an AWS access key id.
fn is_a_token(run: &str) -> bool {
    PREFIXES
        .iter()
        .any(|(prefix, rest)| after(run, prefix).is_some_and(|tail| tail.len() >= *rest))
        || ["AKIA", "ASIA"].iter().any(|prefix| {
            run.strip_prefix(prefix).is_some_and(|tail| {
                tail.len() == 16
                    && tail
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            })
        })
}

/// What follows `prefix` (a family, `?` any lower-case letter) at the start of `run`, when it starts with it.
fn after<'a>(run: &'a str, prefix: &str) -> Option<&'a str> {
    let head = run.get(..prefix.len())?;
    prefix
        .bytes()
        .zip(head.bytes())
        .all(|(p, c)| p == c || (p == b'?' && c.is_ascii_lowercase()))
        .then(|| &run[prefix.len()..])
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

    /// Each issuer's real token format: its prefix and the fewest characters that follow it in a token it issues.
    const REAL: &[(&str, usize)] = &[
        // GitHub: a classic token is the prefix and 36 base62 characters; a fine-grained PAT is 82 after its prefix.
        ("ghp_", 36),
        ("gho_", 36),
        ("ghu_", 36),
        ("ghs_", 36),
        ("ghr_", 36),
        ("github_pat_", 82),
        // GitLab: a personal access token is `glpat-` and 20 characters.
        ("glpat-", 20),
        // Slack: `xox` and a letter for the token type (b bot, p user, a app, s session, r refresh, e rotating, …),
        // then team and user ids and a secret; an app-level token is `xapp-`. Never fewer than 30.
        ("xoxb-", 30),
        ("xoxp-", 30),
        ("xoxa-", 30),
        ("xoxs-", 30),
        ("xoxr-", 30),
        ("xoxe-", 30),
        ("xoxc-", 30),
        ("xapp-", 30),
        // OpenAI and Anthropic: `sk-` and 32 or more (`sk-proj-…`, `sk-ant-…`).
        ("sk-", 32),
    ];

    #[test]
    fn every_issuer_s_real_token_is_a_credential_and_every_slack_token_type_is() {
        for (prefix, real) in REAL {
            let token = format!("{prefix}{}", "A1b2".repeat(30).get(..*real).unwrap());
            assert!(holds_a_credential(&token), "{token}");
            assert_eq!(redacted(&format!("v={token};")), "v=****;", "{token}");
        }
        for letter in 'a'..='z' {
            let token = format!("xox{letter}-1234567890-LEAKSLACKTOKEN");
            assert!(holds_a_credential(&token), "{token}");
        }
        assert_eq!(redacted("xoxe.xoxp-1-LEAKREFRESH0123456789"), "xoxe.****");
        for plain in [
            "xox-1234567890-abc",
            "xoxB-1234567890-abc",
            "xapp",
            "glpat-short",
        ] {
            assert!(!holds_a_credential(plain), "{plain}");
        }
    }

    #[test]
    fn a_url_s_user_information_runs_to_the_last_at_of_its_authority() {
        for (text, shown) in [
            ("https://bob:p@ss@h.example/x", "https://****@h.example/x"),
            ("u:LEAKPW1@LEAKPW2@h.example", "****@h.example"),
            ("'u:p1@p2@h' is not a host", "'****@h' is not a host"),
            (
                "https://bob:LEAKA@LEAKB@reg.example?q=a@b#c@d",
                "https://****@reg.example?q=a@b#c@d",
            ),
            ("https://u:p@h.example/a@b", "https://****@h.example/a@b"),
            ("a u:p@h and v:q@w@k", "a ****@h and ****@k"),
        ] {
            assert_eq!(redacted(text), shown, "{text}");
        }
        for plain in [
            "ssh://git@github.com/acme/x@y",
            "git@github.com:acme/x",
            "a@b@c.example",
            // a name with a scheme and an empty password: an id (a coverage fact's), no credential
            "the coverage fact 'cov:@src/gen.rs' names no item",
        ] {
            assert!(!holds_a_credential(plain), "{plain}");
        }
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

    #[test]
    fn a_value_is_redacted_at_every_depth_and_kept_otherwise() {
        let value = serde_json::json!({
            "ghp_0123456789abcdefABCD": ["main", {"url": "https://bob:pw@h.example/x"}],
            "n": 1,
            "b": true,
        });
        assert_eq!(
            redacted_value(&value),
            serde_json::json!({
                "****": ["main", {"url": "https://****@h.example/x"}],
                "n": 1,
                "b": true,
            })
        );
        assert_eq!(
            redacted_value(&redacted_value(&value)),
            redacted_value(&value)
        );
    }
}
