//! The client's display table (`integrations/vscode/test/fixtures/display-table.json`) is what the host's
//! `remedy::printable` writes for each character it changes: the client's `node:test` proves its door, `shown`,
//! against the same file (`client_display.rs` says why).

use std::path::Path;

/// The display table: what `remedy::printable` writes for each character it changes, a tab apart (the host writes
/// `\t`, the client's door keeps it), and characters it keeps.
struct Table {
    escaped: Vec<(u32, String)>,
    tab: (String, String),
    kept: Vec<u32>,
}

/// The characters the table names as kept: each side of every range the host escapes, and a few that only look like
/// controls (a no-break space, a zero-width space and joiner, a word joiner, a byte-order mark, an emoji).
const KEPT: &[u32] = &[
    0x20, 0x41, 0x7e, 0xa0, 0xe9, 0x61b, 0x61d, 0x200b, 0x200d, 0x2010, 0x2027, 0x202f, 0x2060,
    0x2065, 0x206a, 0xfeff, 0x1f600,
];

/// The table as the host writes it, from `remedy::printable` over every character below U+10000.
fn host_table() -> Table {
    let mut escaped = Vec::new();
    for code in 0..0x10000u32 {
        let Some(c) = char::from_u32(code) else {
            continue;
        };
        let text = c.to_string();
        let display = specforge_common::remedy::printable(&text);
        if code != 0x09 && display != text {
            escaped.push((code, display.to_string()));
        }
    }
    let tab = specforge_common::remedy::printable("\t").to_string();
    Table {
        escaped,
        tab: (tab, "\t".to_string()),
        kept: KEPT.to_vec(),
    }
}

/// `table` as `display-table.json` holds it: one row a line.
fn written(table: &Table) -> String {
    let json = |text: &str| serde_json::to_string(text).unwrap();
    let rows: Vec<String> = table
        .escaped
        .iter()
        .map(|(code, display)| format!("    [{code}, {}]", json(display)))
        .collect();
    let kept: Vec<String> = table.kept.iter().map(u32::to_string).collect();
    format!(
        "{{\n  \"about\": \"What the host's remedy::printable writes for each character below U+10000 it changes (code, display); \
         a tab, which the host writes as \\\\t and the client's shown keeps; and characters both keep. The lsp crate's \
         client_display.rs proves the host against it, test/display.test.ts proves shown.\",\n  \"tab\": {{\"code\": 9, \
         \"host\": {}, \"client\": {}}},\n  \"kept\": [{}],\n  \"escaped\": [\n{}\n  ]\n}}\n",
        json(&table.tab.0),
        json(&table.tab.1),
        kept.join(", "),
        rows.join(",\n")
    )
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn the_display_table_is_what_the_host_writes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../integrations/vscode/test/fixtures/display-table.json");
    let host = host_table();
    let checked: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_default())
            .unwrap_or_default();
    let expected: serde_json::Value = serde_json::from_str(&written(&host)).unwrap();
    for member in ["escaped", "tab", "kept"] {
        assert_eq!(
            checked[member],
            expected[member],
            "{} differs from remedy::printable in `{member}`; the table it writes:\n{}",
            path.display(),
            written(&host)
        );
    }
    // Every kept character is kept, by the host as by the table.
    for code in KEPT {
        let text = char::from_u32(*code).unwrap().to_string();
        assert_eq!(
            specforge_common::remedy::printable(&text),
            text,
            "U+{code:x}"
        );
    }
}
