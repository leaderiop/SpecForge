//! Whether a host's settings run a line. The same files hold a person's allowed commands, their notes and their
//! environment: a line there is only named.

use serde_json::Value;
use specforge_common::written_json::ordinary;

/// Whether `text`, a file a host runs hooks from, runs a command that holds `line`: one that a `command` member of its
/// JSON or its TOML says, or any part of a file that is neither, for the host may still read what we cannot.
pub(super) fn runs(text: &[u8], line: &str) -> bool {
    let text = String::from_utf8_lossy(text);
    let text = text.trim_start_matches('\u{feff}');
    match ordinary(text.as_bytes()) {
        Ok(json) => in_json(&json, line),
        Err(_) => match specforge_hosts::toml_commands(text) {
            Some(said) => said.iter().any(|command| command.contains(line)),
            None => text.contains(line),
        },
    }
}

fn in_json(value: &Value, line: &str) -> bool {
    match value {
        Value::Object(members) => members.iter().any(|(key, value)| {
            let said = value.as_str().filter(|_| specforge_hosts::is_command(key));
            said.is_some_and(|command| command.contains(line)) || in_json(value, line)
        }),
        Value::Array(items) => items.iter().any(|item| in_json(item, line)),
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
