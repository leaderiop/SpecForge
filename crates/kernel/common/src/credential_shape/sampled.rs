//! Random keys of every real format, drawn from a fixed seed, every one masked: what the table in `tests.rs` pins
//! for a few fixed keys, held over 100,000 bodies per family in its issuer's characters and length.
//!
//! The chance that a random body is shown whole, exact, from the word rule (`odds.py` in the re-review-11 fixes: a
//! dynamic programme over segment lengths, the reviewer's, checked by a Monte Carlo on short bodies). A bare body is a
//! key when either reading says so (the family reading, when it starts with a family word, or the bare one), so it is
//! shown whole only when it is a phrase, whatever its first word: the family-word path is in these figures. Before,
//! a bare body that started with a family word was read only as a family's, and was shown whole below 32 after the
//! word (22: 1 in 2.93 million, 32: 1 in 16.2 million).
//!
//! | family | body | chance it is shown whole |
//! |---|---|---|
//! | bare `sk-` (LiteLLM, `token_urlsafe(16)`) | 22 base64url | 1 in 3.58 million |
//! | bare `sk-` (`token_urlsafe(24)`) | 32 base64url | 1 in 4.73 billion |
//! | bare `sk-`, 32 base64url that start with a family word | `svcacct-` and 24 | 1 in 14.7 million (the likeliest) |
//! | bare `sk-` | 48 base64url | 1 in 4.8 * 10^14 |
//! | `sk-None-` | 48 base64url | 1 in 4.8 * 10^14 |
//! | `sk-proj-`, `sk-svcacct-`, `sk-admin-` | 156 base64url | 1 in 3.1 * 10^48 |
//! | `sk-None-`, OpenAI's legacy `sk-`, DeepSeek, `sk-or-v1-` | letters and digits, or hex | never: no joiner, one segment |
//! | `sk-ant-api03-`, `sk-ant-admin01-`, `sk-ant-oat01-` | 93 base64url and `AA` | never: `api03`, `admin01`, `oat01` is no word |
//! | `ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`, `glpat-`, Slack, `AKIA`, `ASIA` | their format | never: a format rule, no phrase reading |
//!
//! So 100,000 draws of the likeliest family show none whole but about once in 36 runs of a different seed; the seed
//! is fixed, so the run is the same everywhere.

use super::*;

/// A body's characters: base64url, letters and digits, lower-case hex, upper-case letters and digits, digits.
const BASE64URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const ALPHANUMERIC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const HEX: &[u8] = b"0123456789abcdef";
const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const DIGITS: &[u8] = b"0123456789";
const FINE_GRAINED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_";

/// How many bodies each family draws.
const DRAWS: usize = 100_000;

/// SplitMix64: a fixed seed gives the same bodies on every machine.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `length` characters of `charset`.
    fn body(&mut self, charset: &[u8], length: usize) -> String {
        (0..length)
            .map(|_| charset[(self.next() % charset.len() as u64) as usize] as char)
            .collect()
    }
}

/// A family: its name, and a key of it drawn from the generator.
type Family = (&'static str, fn(&mut Seeded) -> String);

/// The keys of `families` shown whole, each written as a value of `specforge.json` repeats it (`"!key"`), after
/// [`DRAWS`] draws of each from `seed`.
fn shown_whole(seed: u64, families: &[Family]) -> Vec<String> {
    let mut rng = Seeded(seed);
    let mut whole = Vec::new();
    for (name, draw) in families {
        for _ in 0..DRAWS {
            let key = draw(&mut rng);
            if redacted(&format!("\"!{key}\"")) != "\"!‹masked›\"" {
                whole.push(format!("{name}: {key}"));
            }
        }
    }
    whole
}

#[test]
fn every_sampled_bare_sk_key_is_masked() {
    let families: &[Family] = &[
        ("sk- token_urlsafe(16)", |r| {
            format!("sk-{}", r.body(BASE64URL, 22))
        }),
        ("sk- token_urlsafe(24)", |r| {
            format!("sk-{}", r.body(BASE64URL, 32))
        }),
        ("sk- 48 base64url", |r| {
            format!("sk-{}", r.body(BASE64URL, 48))
        }),
        ("OpenAI legacy sk-", |r| {
            format!("sk-{}", r.body(ALPHANUMERIC, 48))
        }),
        ("DeepSeek sk-", |r| format!("sk-{}", r.body(HEX, 32))),
        // A bare body that happens to start with a family word: the bare reading masks it.
        ("sk- 32 base64url starting with a family word", |r| {
            let family = SECRET_KEY_FAMILIES[(r.next() % 6) as usize];
            format!("sk-{family}{}", r.body(BASE64URL, 32 - family.len()))
        }),
    ];
    let whole = shown_whole(20261213, families);
    assert!(whole.is_empty(), "{} shown whole: {whole:#?}", whole.len());
}

#[test]
fn every_sampled_openai_family_key_is_masked() {
    let families: &[Family] = &[
        ("sk-proj-", |r| {
            format!("sk-proj-{}", r.body(BASE64URL, 156))
        }),
        ("sk-svcacct-", |r| {
            format!("sk-svcacct-{}", r.body(BASE64URL, 156))
        }),
        ("sk-admin-", |r| {
            format!("sk-admin-{}", r.body(BASE64URL, 156))
        }),
        ("sk-None- base64url", |r| {
            format!("sk-None-{}", r.body(BASE64URL, 48))
        }),
        ("sk-None- alphanumeric", |r| {
            format!("sk-None-{}", r.body(ALPHANUMERIC, 48))
        }),
    ];
    let whole = shown_whole(20261214, families);
    assert!(whole.is_empty(), "{} shown whole: {whole:#?}", whole.len());
}

#[test]
fn every_sampled_anthropic_and_openrouter_key_is_masked() {
    let families: &[Family] = &[
        ("sk-ant-api03-", |r| {
            format!("sk-ant-api03-{}AA", r.body(BASE64URL, 93))
        }),
        ("sk-ant-admin01-", |r| {
            format!("sk-ant-admin01-{}AA", r.body(BASE64URL, 93))
        }),
        ("sk-ant-oat01-", |r| {
            format!("sk-ant-oat01-{}AA", r.body(BASE64URL, 93))
        }),
        ("sk-or-v1-", |r| format!("sk-or-v1-{}", r.body(HEX, 64))),
    ];
    let whole = shown_whole(20261215, families);
    assert!(whole.is_empty(), "{} shown whole: {whole:#?}", whole.len());
}

#[test]
fn every_sampled_key_of_another_issuer_is_masked() {
    let families: &[Family] = &[
        ("ghp_", |r| format!("ghp_{}", r.body(ALPHANUMERIC, 36))),
        ("gho_", |r| format!("gho_{}", r.body(ALPHANUMERIC, 36))),
        ("ghu_", |r| format!("ghu_{}", r.body(ALPHANUMERIC, 36))),
        ("ghs_", |r| format!("ghs_{}", r.body(ALPHANUMERIC, 36))),
        ("ghr_", |r| format!("ghr_{}", r.body(ALPHANUMERIC, 36))),
        ("github_pat_", |r| {
            format!("github_pat_{}", r.body(FINE_GRAINED, 82))
        }),
        ("glpat-", |r| format!("glpat-{}", r.body(BASE64URL, 20))),
        ("Slack", |r| {
            let kind =
                ["xoxa", "xoxb", "xoxe", "xoxp", "xoxr", "xoxs", "xapp"][(r.next() % 7) as usize];
            let (team, user) = (r.body(DIGITS, 12), r.body(DIGITS, 13));
            format!("{kind}-{team}-{user}-{}", r.body(ALPHANUMERIC, 24))
        }),
        ("AKIA", |r| format!("AKIA{}", r.body(UPPER, 16))),
        ("ASIA", |r| format!("ASIA{}", r.body(UPPER, 16))),
    ];
    let whole = shown_whole(20261216, families);
    assert!(whole.is_empty(), "{} shown whole: {whole:#?}", whole.len());
}
