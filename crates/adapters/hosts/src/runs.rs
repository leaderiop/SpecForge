//! Whether a host's settings run a line. The same files hold a person's allowed commands, their notes and their
//! environment: a line there is only named.

use serde_json::Value;
use specforge_ops::host::host_json;
use toml_edit::{DocumentMut, Item};

/// Whether `text`, a file a host runs hooks from, runs a command that holds `line`: one that a `command` member of its
/// JSON or its TOML says, or any part of a file that is neither, for the host may still read what we cannot.
pub fn runs(text: &[u8], line: &str) -> bool {
    let text = String::from_utf8_lossy(text);
    let text = text.trim_start_matches('\u{feff}');
    match settings(text) {
        Some(settings) => said(&settings, line),
        None => text.contains(line),
    }
}

/// What a settings file says, JSON or TOML; none when it is neither.
fn settings(text: &str) -> Option<Value> {
    host_json(text.as_bytes())
        .ok()
        .or_else(|| Some(of_toml(text.parse::<DocumentMut>().ok()?.as_item())))
}

/// `item` as JSON has it, its strings alone: no other value holds a line.
fn of_toml(item: &Item) -> Value {
    if let Some(table) = item.as_table_like() {
        let members = table.iter().map(|(key, item)| (key.into(), of_toml(item)));
        return Value::Object(members.collect());
    }
    if let Some(tables) = item.as_array_of_tables() {
        let tables = tables
            .iter()
            .map(|table| of_toml(&Item::Table(table.clone())));
        return Value::Array(tables.collect());
    }
    if let Some(values) = item.as_array() {
        let values = values
            .iter()
            .map(|value| of_toml(&Item::Value(value.clone())));
        return Value::Array(values.collect());
    }
    item.as_str().map_or(Value::Null, Value::from)
}

fn said(value: &Value, line: &str) -> bool {
    match value {
        Value::Object(members) => members.iter().any(|(key, value)| {
            let command = value.as_str().filter(|_| key.starts_with("command"));
            command.is_some_and(|command| command.contains(line)) || said(value, line)
        }),
        Value::Array(items) => items.iter().any(|item| said(item, line)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_run_where_a_command_says_it_and_only_named_elsewhere() {
        const LINE: &str = "specforge hook a.b ";
        for (text, run) in [
            (
                r#"{"hooks": [{"x": {"command": "specforge hook a.b -x"}}]}"#,
                true,
            ),
            (r#"{"commandWindows": "specforge hook a.b -x"}"#, true),
            (
                r#"{"allow": ["Bash(specforge hook a.b -x)"], "command": "ls"}"#,
                false,
            ),
            // serde_json's private name for a raw value hides nothing beside it.
            (
                r#"{"$serde_json::private::RawValue": "1", "command": "specforge hook a.b -x"}"#,
                true,
            ),
            (
                "[[hooks.PreToolUse]]\n[[hooks.PreToolUse.hooks]]\ncommand = 'specforge hook a.b -x'\n",
                true,
            ),
            ("hooks = [{ command = \"specforge hook a.b -x\" }]\n", true),
            (
                "# specforge hook a.b -x\nnote = \"specforge hook a.b -x\"\n",
                false,
            ),
            (
                "// JSON with a comment\n{\"command\": \"specforge hook a.b -x\"}",
                true,
            ),
            ("", false),
        ] {
            assert_eq!(runs(text.as_bytes(), LINE), run, "{text}");
        }
        assert!(runs(b"\xff specforge hook a.b -x", LINE), "no text at all");
    }
}
