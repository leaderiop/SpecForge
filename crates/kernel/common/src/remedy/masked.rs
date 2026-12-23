//! Escaping always masks (D-25): every escape of this module masks each credential on the raw text before it writes
//! an escape, so a key right after an escaped character is masked, and masking what an escape wrote finds nothing
//! more, whatever order a caller takes.

use super::*;

const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";

/// Each control, bidirectional or C1 character a key can follow, as the text holds it.
const BEFORE: [&str; 7] = ["\n", "\t", "\r", "\u{202e}", "\u{1b}", "\u{9b}", " "];

#[test]
fn every_escape_masks_a_key_right_after_any_character_it_escapes() {
    for before in BEFORE {
        let text = format!("a{before}{KEY}");
        for (name, shown) in [
            ("printable", printable(&text).0),
            ("printable_lines", printable_lines(&text).0),
            (
                "command",
                crate::remedy::command("specforge login {}", &[&text]).0,
            ),
            ("escaped", escaped(&text, true).into_owned()),
        ] {
            assert!(!shown.contains(KEY), "{name}: {shown}");
            assert!(shown.contains("‹masked›"), "{name}: {shown}");
            // Masked again (a later mask of escaped text turned back by hand): nothing changes.
            assert_eq!(
                crate::credential_shape::redacted(&shown),
                shown.as_str(),
                "{name}"
            );
        }
    }
    // A key that is a bare shell word is never written bare.
    assert_eq!(
        crate::remedy::command("specforge login {}", &[KEY]),
        "specforge login '‹masked›'"
    );
    // Text that holds no credential is written as before.
    assert_eq!(
        printable("sk-learn-pipeline\u{202e}x"),
        r"sk-learn-pipeline\u{202e}x"
    );
    assert!(matches!(escaped("plain", false), Cow::Borrowed("plain")));
}

#[test]
fn display_json_is_masked_on_each_string_s_value_not_on_its_escapes() {
    // serde_json writes the line feed as `\n` and leaves U+202E raw: the key follows `n` in the text.
    let value = serde_json::json!({ "a\n": [format!("x\n{KEY}"), format!("y\u{202e}{KEY}"), "sk-learn"], KEY: 1 });
    let text = printable_json(&value).unwrap().0;
    assert!(!text.contains(KEY), "{text}");
    assert!(!text.contains('\u{202e}'), "{text}");
    let read: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        read,
        serde_json::json!({ "a\n": ["x\n‹masked›", "y\u{202e}‹masked›", "sk-learn"], "‹masked›": 1 })
    );
    assert_eq!(
        printable_json(&serde_json::json!({"a": "sk-learn"})).unwrap(),
        "{\"a\":\"sk-learn\"}"
    );
}

/// The data door is the display door's other half (D-26): what a program acts on keeps every key, escaped only.
#[test]
fn data_json_keeps_each_key_a_display_line_masks() {
    let value =
        serde_json::json!({ "file": format!("spec/{KEY}/a.spec"), "text": format!("x\n{KEY}") });
    let data = String::from(json_document(&value, false).unwrap());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&data).unwrap(),
        value
    );
    let shown = printable_json(&value).unwrap();
    assert!(!shown.0.contains(KEY), "{shown}");
    assert_eq!(
        String::from(exact_json(&format!("{{\"a\": \"x\\n{KEY}\"}}"))),
        format!("{{\"a\": \"x\\n{KEY}\"}}")
    );
}

/// The four user informations whose tab, line feed or carriage return the url crate strips (D-26(3)): one escape
/// masks the password, as a second one would.
const STRIPPED: [&str; 4] = [
    "https://bob:\nLEAKPW@reg.example/x",
    "https://bob:\tLEAKPW@reg.example/x",
    "https://bob:\rLEAKPW@reg.example/x",
    "https://bob\n:LEAKPW@reg.example/x",
];

#[test]
fn a_password_after_a_character_the_url_crate_strips_is_masked_by_one_escape() {
    for text in STRIPPED {
        for (name, shown) in [
            ("printable", printable(text).0),
            ("printable_lines", printable_lines(text).0),
            (
                "command",
                crate::remedy::command("specforge login {}", &[text]).0,
            ),
            ("printable_json", printable_json(text).unwrap().0),
        ] {
            assert!(!shown.contains("LEAKPW"), "{name}: {shown}");
            assert!(
                shown.contains("https://‹masked›@reg.example/x"),
                "{name}: {shown}"
            );
        }
    }
    // A user name alone, its token split by what the url crate strips, is still a token.
    let split = format!(
        "https://ghp_{}\n{}@h.example/x",
        "A1b2C3d4E5".repeat(2),
        &"f6G7h8".repeat(3)[..16]
    );
    assert_eq!(printable(&split), "https://‹masked›@h.example/x");
    // Nothing else changes: a line feed after a URL's host still ends nothing a mask reads, and no `@` follows.
    assert_eq!(
        printable("see https://h.example\nnext"),
        "see https://h.example\\nnext"
    );
}

/// Masking across a line break stays (D-27(3), the safe side): in a file's text a URL whose authority a line feed or a
/// tab splits from an `@` on the next line or after the tab reads as one user information, as the url crate would
/// read it, so the mask writes one line and the host before the break is gone. Intended, as `user_information` says.
#[test]
fn a_user_information_across_a_line_break_is_masked_as_one() {
    assert_eq!(
        printable_lines("see http://localhost:8080\nops@example.com"),
        "see http://‹masked›@example.com"
    );
    assert_eq!(
        printable_lines("https://h.example:443\tadmin@corp.example"),
        "https://‹masked›@corp.example"
    );
    assert_eq!(
        printable("see http://localhost:8080\nops@example.com"),
        "see http://‹masked›@example.com"
    );
    // With no `@` after the break, the line break and both lines stay.
    assert_eq!(
        printable_lines("see http://localhost:8080\nops"),
        "see http://localhost:8080\nops"
    );
}

/// Masking what an escape wrote finds nothing more (D-26(3)): every display escape of the module, over each escaped
/// character before, inside and after a URL's user information and a token, written by hand and generated.
#[test]
fn masking_what_an_escape_wrote_finds_nothing_more() {
    const ESCAPED: [&str; 14] = [
        "\n", "\t", "\r", "\u{202e}", "\u{1b}", "\u{9b}", "\u{7f}", "\u{2028}", " ", "\u{e9}",
        "\u{b}", "\u{c}", "\u{85}", "\u{2029}",
    ];
    let mut texts: Vec<String> = STRIPPED.iter().map(|text| text.to_string()).collect();
    for a in ESCAPED {
        for b in ESCAPED {
            texts.push(format!("https://u{a}:{b}p@h.example/x"));
            texts.push(format!("x{a}https://u:p{b}w@h.example/{a}y"));
            texts.push(format!("see https://bob:{a}LEAK{b}PW@reg.example/x"));
            texts.push(format!("{a}{KEY}{b}"));
            texts.push(format!("a{a}AKIA{}{b}", "LEAKAKIA01234567"));
            texts.push(format!("p%E2%80%AE{a}{KEY}%1B{b}"));
        }
    }
    for text in &texts {
        for (name, shown) in [
            ("printable", printable(text).0),
            ("printable_lines", printable_lines(text).0),
            (
                "command",
                crate::remedy::command("specforge login {}", &[text]).0,
            ),
            ("printable_json", printable_json(text).unwrap().0),
        ] {
            assert_eq!(
                crate::credential_shape::redacted(&shown),
                shown.as_str(),
                "{name} of {text:?}"
            );
        }
    }
}

#[test]
fn a_held_value_is_masked_in_every_string_and_key() {
    let mut value = serde_json::json!({ format!("k\n{KEY}"): [format!("v\u{1b}{KEY}")], "starter_template": format!("a\n{KEY}\n") });
    hold_printable(&mut value, DECLARED_LINES);
    assert_eq!(
        value,
        serde_json::json!({ "k\\n‹masked›": ["v\\u{1b}‹masked›"], "starter_template": "a\n‹masked›\n" })
    );
}

#[test]
fn printable_lines_at_moves_a_byte_past_each_mask_and_each_escape() {
    let text = format!("a\u{1b}b {KEY} c\u{202e}d https://u:p@h.example/x e");
    let shown = printable_lines(&text).0;
    assert!(!shown.contains(KEY), "{shown}");
    let key_at = text.find(KEY).unwrap();
    let user_at = text.find("u:p").unwrap();
    for (at, c) in text.char_indices() {
        let inside =
            (key_at..key_at + KEY.len()).contains(&at) || (user_at..user_at + 3).contains(&at);
        let there = shown[printable_lines_at(&text, at)..].chars().next();
        assert!(
            inside || there == Some(c) || there == Some('\\'),
            "{at} {c:?} -> {there:?} in {shown}"
        );
        if inside {
            assert!(
                there.is_some_and(|t| crate::credential_shape::MASK.contains(t)
                    || t == ' '
                    || t == '@'),
                "{at} -> {there:?}"
            );
        }
    }
    assert_eq!(printable_lines_at(&text, text.len()), shown.len());
    assert_eq!(
        printable_lines_at(&text, key_at + KEY.len()),
        shown.find(" c").unwrap()
    );
}

/// Every object key is held as every string is (D-33(10)): one that is a credential and nothing else is masked, at any
/// depth, and keys then alike are numbered, so each member stays. Through the data door a key is only escaped.
#[test]
fn every_key_is_held_as_every_string_is() {
    let other = KEY.replace("sk-2", "sk-3");
    let value = serde_json::json!({
        KEY: 1, other.as_str(): 2, "plain": {format!("a {KEY}\u{1b}"): KEY}, "‹masked› (2)": 3,
    });
    let mut shown = value.clone();
    hold_printable(&mut shown, &[]);
    assert_eq!(
        shown,
        serde_json::json!({
            "‹masked›": 1, "‹masked› (3)": 2, "plain": {"a ‹masked›\\u{1b}": "‹masked›"}, "‹masked› (2)": 3,
        })
    );
    let mut again = shown.clone();
    hold_printable(&mut again, &[]);
    assert_eq!(again, shown, "holding is idempotent");
    let mut exact = value;
    hold_exact(&mut exact, &[]);
    assert_eq!(exact[KEY], 1);
    assert_eq!(exact["plain"][format!("a {KEY}\\u{{1b}}")], KEY);
}
