//! The mask reads escapes (D-27(2), D-28(6)): whatever escape a writer made of a text in a form the mask reads (Rust's
//! Debug, `escape_debug`, `escape_default`, `[u8]::escape_ascii`, serde_json, JSON's `\uXXXX`, the data door, C's and
//! git's octal, Python's `\U`, YAML's named escapes, caret notation, a backslash escape percent-encoded, an escape
//! escaped again), one mask of what it wrote finds every key the raw text held, after, before or between any control
//! or bidirectional character. This takes the place of a text guard over `{:?}`: what is written past common's doors
//! is masked when it reaches one, whoever escaped it.

use super::*;

/// One key of each issuer's format ([`FIXED`], [`GITLAB`], [`FORMATS`]), each `sk-` family ([`SECRET_KEY_FAMILIES`]) and a bare `sk-` key,
/// each in its real length and characters.
fn keys() -> Vec<String> {
    let body = |n: usize| "u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wE".repeat(4)[..n].to_string();
    let mut keys: Vec<String> = Vec::new();
    let fixed = FIXED.iter().map(|(prefix, _, _)| *prefix);
    let looser = FORMATS.iter().map(|(prefix, _)| *prefix);
    for prefix in fixed.chain([GITLAB.0]).chain(looser) {
        keys.push(match prefix {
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

/// `text` with each character outside printable ASCII written by `escape`, and a backslash written `\\`.
fn each(text: &str, escape: impl Fn(char) -> String) -> String {
    text.chars()
        .map(|c| match c {
            '\\' => "\\\\".to_string(),
            ' '..='~' => c.to_string(),
            _ => escape(c),
        })
        .collect()
}

/// YAML's escape of `c` (YAML 1.2, 5.7): a named escape where it has one, else `\x`, `\u` or `\U`.
fn yaml(c: char) -> String {
    match c {
        '\0' => "\\0".into(),
        '\u{7}' => "\\a".into(),
        '\u{8}' => "\\b".into(),
        '\t' => "\\t".into(),
        '\n' => "\\n".into(),
        '\u{b}' => "\\v".into(),
        '\u{c}' => "\\f".into(),
        '\r' => "\\r".into(),
        '\u{1b}' => "\\e".into(),
        '\u{85}' => "\\N".into(),
        '\u{a0}' => "\\_".into(),
        '\u{2028}' => "\\L".into(),
        '\u{2029}' => "\\P".into(),
        c if (c as u32) < 0x100 => format!("\\x{:02x}", c as u32),
        c => format!("\\u{:04x}", c as u32),
    }
}

/// Caret notation of `c`: a C0 character as `^@`..`^_`, DEL as `^?`; any other character as it is.
fn caret(c: char) -> String {
    match c as u32 {
        code @ 0..0x20 => format!("^{}", char::from(b'@' + code as u8)),
        0x7f => "^?".into(),
        _ => c.to_string(),
    }
}

/// Each escape a writer outside common's doors makes of a whole text, by name: one per form the mask reads.
#[expect(
    clippy::disallowed_methods,
    reason = "the escapes the mask must read: each is what another writer makes of a text"
)]
fn forms(text: &str) -> Vec<(&'static str, String)> {
    let octal: String = text
        .bytes()
        .map(|b| match b {
            b'\\' => "\\\\".to_string(),
            b' '..=b'~' => char::from(b).to_string(),
            _ => format!("\\{b:03o}"),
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
        (
            "JSON \\uXXXX",
            each(text, |c| format!("\\u{:04x}", c as u32)),
        ),
        ("exact", String::from(crate::remedy::exact(text))),
        (
            "json_document",
            String::from(crate::remedy::json_document(text, false).expect("a string is JSON")),
        ),
        ("C and git octal \\NNN", octal),
        (
            "Python \\UXXXXXXXX",
            each(text, |c| format!("\\U{:08x}", c as u32)),
        ),
        ("YAML", each(text, yaml)),
        ("caret ^X", text.chars().map(caret).collect::<String>()),
        (
            "Debug percent-encoded %5C",
            format!("{text:?}").replace('\\', "%5C"),
        ),
    ]
}

/// How many forms [`forms`] writes.
const FORMS: usize = 14;

#[test]
fn one_mask_of_each_form_read_finds_every_key_after_before_or_between_any_control() {
    let keys = keys();
    let controls = controls();
    let mut checked = 0;
    for key in &keys {
        for c in &controls {
            // A `^` before the control is written before every escape form, and a backslash before every caret form
            // (D-29(2)): where two forms overlap, the escape that ends where the key starts is read.
            for raw in [
                format!("a{c}{key}"),
                format!("{key}{c}b"),
                format!("{c}{key}{c}"),
                format!("see https://bob:{c}{key}@reg.example/x"),
                format!("a^{c}{key}"),
                format!("a\\{c}{key}"),
            ] {
                let forms = forms(&raw);
                assert_eq!(forms.len(), FORMS);
                for (form, written) in forms {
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
    assert_eq!(checked, keys.len() * controls.len() * 6 * FORMS);
}

/// Every form RR14-05 named that no writer of the product makes, a key right after each: masked by one mask, through
/// [`redacted`], `printable` and `printable_lines` alike.
#[test]
fn every_escape_form_the_doc_names_masks_a_key_right_after_it() {
    let key = &keys()[0];
    for form in [
        "\\011",
        "\\033",
        "\\342\\200\\256",
        "\\0",
        "\\U0000202e",
        "\\U0000001B",
        "\\L",
        "\\N",
        "\\P",
        "\\_",
        "\\c",
        "\\k",
        "\\ ",
        "\\é",
        "^I",
        "^@",
        "^_",
        "^?",
        "%5Ct",
        "%5Cu202e",
        "%5C%5Cn",
        "%5Cx1b",
        "\\u{1b}",
        "\\u001B",
        "\\x1B",
        "\\\\\\t",
        // Where two forms overlap (D-29(2)): a `^` before a backslash escape or a caret form, a backslash before a
        // caret form, and the earlier reading of each (`^\` and `^^` caret notation, an escaped `\^`).
        "^\\t",
        "^\\n",
        "^\\r",
        "^\\0",
        "^\\u001b",
        "^\\x1b",
        "^\\u{1b}",
        "^\\\\t",
        "^^I",
        "^^^I",
        "\\^I",
        "\\\\^I",
        "^\\",
        "^^",
        "\\^",
    ] {
        let text = format!("a{form}{key}");
        let masked = format!("a{form}{MASK}");
        assert_eq!(redacted(&text), masked.as_str(), "{form}");
        assert_eq!(crate::remedy::printable(&text), masked.as_str(), "{form}");
        assert_eq!(
            crate::remedy::printable_lines(&text),
            masked.as_str(),
            "{form}"
        );
    }
}

/// A terminal reads an ANSI control sequence (ESC `[` or CSI, its parameter and intermediate bytes, and a final byte)
/// whole and shows none of it, so a key right after one (`bad\u{1b}[2Jghp_…`, a refused plan's field name) is shown
/// whole however its letters are joined to the sequence's: the mask reads the sequence as one boundary, raw and in
/// every form a writer makes of it.
#[test]
fn a_key_right_after_an_ansi_control_sequence_is_masked_in_every_form() {
    let mut checked = 0;
    for key in &keys() {
        for sequence in [
            "\u{1b}[2J",
            "\u{1b}[31m",
            "\u{1b}[0;1;38;5;196m",
            "\u{1b}[?25l",
            "\u{1b}[ q",
            "\u{9b}2J",
            "\u{9b}1;2H",
        ] {
            let raw = format!("bad{sequence}{key}");
            assert!(!redacted(&raw).contains(key.as_str()), "{raw:?}");
            for (form, written) in forms(&raw) {
                assert!(
                    !redacted(&written).contains(key.as_str()),
                    "{form} of {raw:?}: {written}"
                );
                let shown = crate::remedy::printable(&written).to_string();
                assert!(!shown.contains(key.as_str()), "{form} of {raw:?}: {shown}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, keys().len() * 7 * FORMS);
    // A sequence with no final byte, or text that only looks like one, adds no boundary: what holds no key is whole.
    for plain in [
        "\\u{1b}[31mred",
        "a\u{1b}[",
        "x[2Jy",
        "\\x1b[2Jsk-learn-pipeline",
    ] {
        assert!(matches!(redacted(plain), Cow::Borrowed(_)), "{plain:?}");
    }
}

/// Every other escape a terminal acts on and shows nothing of hides the end of a key's run too (D-33(5)): ECMA-35's
/// (`ESC ( B`, which `tput sgr0` writes), a private or a C1 one (`ESC 7`, `ESC c`), one that starts a string, a control
/// sequence holding a C0 character, one cut before its final byte, and the Linux console's own. Raw and in every form.
#[test]
fn a_key_right_after_any_terminal_escape_is_masked_in_every_form() {
    let escapes = [
        // ECMA-35: designations, and a coding system.
        "\u{1b}(B",
        "\u{1b})0",
        "\u{1b}-A",
        "\u{1b}%G",
        "\u{1b}%/G",
        "\u{1b} F",
        "\u{1b}#8",
        "\u{1b}-",
        // Private and C1 functions, and those that start a string.
        "\u{1b}7",
        "\u{1b}8",
        "\u{1b}c",
        "\u{1b}M",
        "\u{1b}N",
        "\u{1b}O",
        "\u{1b}P",
        "\u{1b}X",
        "\u{1b}_",
        "\u{1b}k",
        "\u{1b}^",
        "\u{1b}=",
        "\u{1b}>",
        // A C0 character inside one is acted on, and the sequence goes on.
        "\u{1b}[2\u{7}J",
        "\u{1b}[0\rm",
        "\u{1b}\u{8}7",
        "\u{1b}(\u{7f}B",
        "\u{9b}3\u{b}1m",
        // Cut before the final byte, which is then the key's own first letter.
        "\u{1b}[1",
        "\u{1b}[38;5;196",
        "\u{1b}[?25",
        "\u{1b}[1-",
        "\u{9b}1",
        "\u{1b}]0",
        "\u{1b}P1",
        // Parameters after an intermediate byte: malformed, and still read to a final byte.
        "\u{1b}[ 1m",
        // A device control string's start, and the Linux console's function key and palette.
        "\u{1b}P1$r",
        "\u{90}0;1q",
        "\u{1b}[[A",
        "\u{9b}[A",
        "\u{1b}]R",
        "\u{1b}]P0112233",
        "\u{9d}R",
        // A backslash before the next one's ESC or CSI: a string sequence ends in `ESC \`, and names nothing after it.
        "\u{1b}]8;;\u{1b}\\\u{1b}[32m",
        "\u{1b}\\\u{1b}[0m",
        "\\\u{1b}(B",
        "\\\u{1b}c",
        "\\\u{9b}32m",
        "\\\\\u{1b}[1",
    ];
    let mut checked = 0;
    for key in &keys() {
        for escape in escapes {
            let raw = format!("bad{escape}{key}");
            assert!(!redacted(&raw).contains(key.as_str()), "{raw:?}");
            for (form, written) in forms(&raw) {
                assert!(
                    !redacted(&written).contains(key.as_str()),
                    "{form} of {raw:?}: {written}"
                );
                checked += 1;
            }
            // terminfo and bash write ESC as `\E`.
            let named = raw.replace('\u{1b}', "\\E");
            assert!(!redacted(&named).contains(key.as_str()), "{named}");
        }
    }
    assert_eq!(checked, keys().len() * escapes.len() * FORMS);
    // The host's word and what follows the key stay: only the key is masked.
    let key = &keys()[0];
    assert_eq!(
        redacted(&format!("a\u{1b}(B{key} b")),
        "a\u{1b}(B‹masked› b"
    );
    assert_eq!(
        redacted(&format!("a\\u{{1b}}(B{key} b")),
        "a\\u{1b}(B‹masked› b"
    );
    for plain in [
        "\u{1b}(Bsk-learn-pipeline",
        "\\033[1mbold\\033(B\\033[m",
        "C:\\Edit\\33\\x1b",
        "\u{1b}]Psk-learn-pipeline",
        "\u{1b}",
        "\u{9d}",
        "\\e[",
    ] {
        assert!(matches!(redacted(plain), Cow::Borrowed(_)), "{plain:?}");
    }
}

/// What the escape reading adds is only more: text that holds no key is shown as it was, and a key the text as written
/// already shows is masked once, its escape kept.
#[test]
fn reading_escapes_as_boundaries_masks_only_the_key() {
    let key = &keys()[0];
    assert_eq!(redacted(&format!("a\\t{key}")), "a\\t‹masked›");
    assert_eq!(
        redacted(&format!("a\\u{{202e}}{key}")),
        "a\\u{202e}‹masked›"
    );
    assert_eq!(
        redacted(&format!("a\\u001b{key}\\n")),
        "a\\u001b‹masked›\\n"
    );
    assert_eq!(redacted(&format!("a\\\\t{key}")), "a\\\\t‹masked›");
    assert_eq!(
        redacted(&format!("C:\\tools\\{key}")),
        "C:\\tools\\‹masked›"
    );
    for plain in [
        "C:\\tools\\new\\x.txt",
        "a\\tsk-learn-pipeline",
        "\\u{1b}[31mred",
        "\\",
        "x\\u{",
        "\\uZZZZ",
        "\\bsk-[A-Za-z0-9]{20,}\\b",
        "\\textbf{sk-learn-pipeline} \\newline",
        "a\\tsk-admin-Dashboard-Release-Notes-2024-Q3-Final",
        "a\\nsk-proj-Quarterly_Roadmap_Review_2024_Q3_Notes",
        "\\task-sk-1",
        "C:\\users\\u2024Q3sk-Notes",
        "x^2 + y^3 = z^Q",
        "100%5C of it",
        "\\u{1F600}",
        "\\u{   }",
    ] {
        assert!(matches!(redacted(plain), Cow::Borrowed(_)), "{plain}");
    }
}

/// The reading's false matches stay (D-27(3), D-28(3), the safe side), as the module's doc says: an escape's letter
/// joined to a key's prefix reads as a key, and an escaped quote reads as a boundary that ends no user information.
#[test]
fn what_the_reading_masks_that_holds_no_key_is_masked_on_the_safe_side() {
    for (text, shown) in [
        (
            "C:\\work\\ask-ProjectAlphaNotes2024Report\\x.txt",
            "C:\\work\\a‹masked›\\x.txt",
        ),
        (
            "C:\\x\\esk-a1b2c3d4e5f6g7h8i9j0k1l2\\y",
            "C:\\x\\e‹masked›\\y",
        ),
        (
            "[\\\"http://localhost:8080\\\",\\\"ops@example.com\\\"]",
            "[\\\"http://‹masked›@example.com\\\"]",
        ),
        (
            "\\u0022http://localhost:8080\\u0022,\\u0022ops@example.com\\u0022",
            "\\u0022http://‹masked›@example.com\\u0022",
        ),
    ] {
        assert_eq!(redacted(text), shown, "{text}");
        assert_eq!(crate::remedy::printable(text), shown, "{text}");
    }
    // The same text unescaped holds no key and no user information: whole.
    for text in [
        "C:/work/ask-ProjectAlphaNotes2024Report/x.txt",
        "[\"http://localhost:8080\",\"ops@example.com\"]",
    ] {
        assert!(matches!(redacted(text), Cow::Borrowed(_)), "{text}");
    }
}

/// The readings map a credential back to every byte it was read from, its escape included, wherever the reading
/// widened or narrowed the text before it.
#[test]
fn a_credential_found_in_a_reading_is_masked_on_the_bytes_it_was_read_from() {
    let key = &keys()[0];
    assert_eq!(
        redacted(&format!("é%E2%80%AE\\n{key} and \\U0000202e{key}%20x")),
        "é%E2%80%AE\\n‹masked› and \\U0000202e‹masked›%20x"
    );
    // A key whose own letters are escaped is masked with its escapes.
    assert_eq!(redacted(&format!("p/%67{}", &key[1..])), "p/‹masked›");
    assert_eq!(
        redacted(&format!("p/%5Ct%67{}", &key[1..])),
        "p/%5Ct‹masked›"
    );
}
