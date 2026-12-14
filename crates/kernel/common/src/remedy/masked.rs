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
            assert!(shown.contains("****"), "{name}: {shown}");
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
        "specforge login '****'"
    );
    // Text that holds no credential is written as before.
    assert_eq!(
        printable("sk-learn-pipeline\u{202e}x"),
        r"sk-learn-pipeline\u{202e}x"
    );
    assert!(matches!(escaped("plain", false), Cow::Borrowed("plain")));
}

#[test]
fn json_is_masked_on_each_string_s_value_not_on_its_escapes() {
    // serde_json writes the line feed as `\n` and leaves U+202E raw: the key follows `n` in the text.
    let value = serde_json::json!({ "a\n": [format!("x\n{KEY}"), format!("y\u{202e}{KEY}"), "sk-learn"], KEY: 1 });
    for pretty in [false, true] {
        let text = json_document(&value, pretty).unwrap();
        assert!(!text.contains(KEY), "{text}");
        let read: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            read,
            serde_json::json!({ "a\n": ["x\n****", "y\u{202e}****", "sk-learn"], "****": 1 })
        );
    }
    // Another program's JSON keeps its layout, but a string that held a key, written again from its masked value.
    let written = format!(
        "{{\n\t\"a\": \"x\\n{KEY}\",\r\n\t\"b\": \"y\u{202e}{KEY}\", \"c\": \"\\u00e9\"\n}}\n"
    );
    let held = printable_json(&written);
    assert_eq!(
        held,
        "{\n\t\"a\": \"x\\n****\",\r\n\t\"b\": \"y\\u202e****\", \"c\": \"\\u00e9\"\n}\n"
    );
    // Text that is no JSON is a document: masked, then escaped.
    assert_eq!(
        printable_json(&format!("not json\n{KEY}\u{1b}")),
        "not json\n****\\u{1b}"
    );
    assert!(matches!(
        printable_json("{\"a\": \"sk-learn\"}"),
        Cow::Borrowed(_)
    ));
}

#[test]
fn a_held_value_is_masked_in_every_string_and_key() {
    let mut value = serde_json::json!({ format!("k\n{KEY}"): [format!("v\u{1b}{KEY}")], "starter_template": format!("a\n{KEY}\n") });
    hold_printable(&mut value, DECLARED_LINES);
    assert_eq!(
        value,
        serde_json::json!({ "k\\n****": ["v\\u{1b}****"], "starter_template": "a\n****\n" })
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
                there.is_some_and(|t| t == '*' || t == ' ' || t == '@'),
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
