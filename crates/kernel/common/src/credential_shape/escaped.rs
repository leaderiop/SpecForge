//! The mask reads escapes (D-27(2)): whatever escape another writer made of a text (Rust's Debug, `escape_debug`,
//! `escape_default`, `[u8]::escape_ascii`, serde_json, JSON's `\uXXXX`, the data door, an escape escaped again), one
//! mask of what it wrote finds every key the raw text held, after, before or between any control or bidirectional
//! character. This takes the place of a text guard over `{:?}`: what is written past common's doors is masked when it
//! reaches one, whoever escaped it.

use super::*;

/// One key of each issuer's format ([`FORMATS`]), each `sk-` family ([`SECRET_KEY_FAMILIES`]) and a bare `sk-` key,
/// each in its real length and characters.
fn keys() -> Vec<String> {
    let body = |n: usize| "u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wE".repeat(4)[..n].to_string();
    let mut keys: Vec<String> = Vec::new();
    for (prefix, _) in FORMATS {
        keys.push(match *prefix {
            "ghp_" | "gho_" | "ghu_" | "ghs_" | "ghr_" => format!("{prefix}{}", body(36)),
            "github_pat_" => format!("{prefix}{}", body(82)),
            "glpat-" => format!("{prefix}{}", body(20)),
            "sk-" => format!("{prefix}{}", body(32)),
            "AKIA" | "ASIA" => format!("{prefix}LEAKAKIA01234567"),
            slack => format!("{slack}123456789-{}", body(24)),
        });
    }
    for family in SECRET_KEY_FAMILIES {
        keys.push(format!("sk-{family}{}", body(48)));
    }
    keys
}

/// Every character the display door escapes: C0, DEL, C1, and each bidirectional control and line separator.
fn controls() -> Vec<char> {
    (0u32..0x20)
        .chain([0x7f])
        .chain(0x80..0xa0)
        .chain([0x061c, 0x200e, 0x200f, 0x2028, 0x2029])
        .chain(0x202a..=0x202e)
        .chain(0x2066..=0x2069)
        .filter_map(char::from_u32)
        .collect()
}

/// Each escape a writer outside common's doors makes of a whole text, by name.
#[expect(
    clippy::disallowed_methods,
    reason = "the escapes the mask must read: each is what another writer makes of a text"
)]
fn forms(text: &str) -> Vec<(&'static str, String)> {
    let json_ascii: String = text
        .chars()
        .map(|c| match c {
            ' '..='~' => c.to_string(),
            _ => format!("\\u{:04x}", c as u32),
        })
        .collect();
    vec![
        ("Debug", format!("{text:?}")),
        ("Debug of Debug", format!("{:?}", format!("{text:?}"))),
        ("escape_debug", text.escape_debug().to_string()),
        ("escape_default", text.escape_default().to_string()),
        ("escape_ascii", text.as_bytes().escape_ascii().to_string()),
        (
            "serde_json",
            serde_json::to_string(text).expect("a string is JSON"),
        ),
        ("JSON \\uXXXX", json_ascii),
        ("exact", String::from(crate::remedy::exact(text))),
        (
            "json_document",
            String::from(crate::remedy::json_document(text, false).expect("a string is JSON")),
        ),
    ]
}

#[test]
fn one_mask_of_any_escape_finds_every_key_after_before_or_between_any_control() {
    let keys = keys();
    let controls = controls();
    let mut checked = 0;
    for key in &keys {
        for c in &controls {
            for raw in [
                format!("a{c}{key}"),
                format!("{key}{c}b"),
                format!("{c}{key}{c}"),
                format!("see https://bob:{c}{key}@reg.example/x"),
            ] {
                for (form, written) in forms(&raw) {
                    assert!(
                        written.contains(key.as_str()),
                        "{form} of {raw:?} hides the key itself"
                    );
                    let masked = redacted(&written);
                    assert!(
                        !masked.contains(key.as_str()),
                        "{form} of {raw:?}: {masked}"
                    );
                    let shown = crate::remedy::printable(&written);
                    assert!(
                        !shown.to_string().contains(key.as_str()),
                        "{form} of {raw:?}: {shown}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, keys.len() * controls.len() * 4 * 9);
}

/// What the escape reading adds is only more: text that holds no key is shown as it was, and a key the text as written
/// already shows is masked once, its escape kept.
#[test]
fn reading_escapes_as_boundaries_masks_only_the_key() {
    let key = &keys()[0];
    assert_eq!(redacted(&format!("a\\t{key}")), "a\\t****");
    assert_eq!(redacted(&format!("a\\u{{202e}}{key}")), "a\\u{202e}****");
    assert_eq!(redacted(&format!("a\\u001b{key}\\n")), "a\\u001b****\\n");
    assert_eq!(redacted(&format!("a\\\\t{key}")), "a\\\\t****");
    assert_eq!(redacted(&format!("C:\\tools\\{key}")), "C:\\tools\\****");
    for plain in [
        "C:\\tools\\new\\x.txt",
        "a\\tsk-learn-pipeline",
        "\\u{1b}[31mred",
        "\\",
        "x\\u{",
        "\\uZZZZ",
    ] {
        assert!(matches!(redacted(plain), Cow::Borrowed(_)), "{plain}");
    }
}
