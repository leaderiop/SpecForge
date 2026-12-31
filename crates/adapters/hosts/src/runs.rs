//! Whether a host's settings run a line. The same files hold a person's allowed commands, their notes and their
//! environment: a line there is only named.

use serde_json::Value;
use specforge_ops::host::host_json;
use toml_edit::{DocumentMut, Item};

/// Where a host's settings hold what it runs. All else in the file is about something else: what is allowed, an environment,
/// a server.
const RUN_FROM: [&str; 2] = ["hooks", "statusLine"];

/// Whether `text`, a file a host runs hooks from, runs `line`: a handler of its JSON or its TOML that stands where the host runs
/// from has it as what it runs, or any part of a file that is neither has, for the host may still read what we cannot.
pub fn runs(text: &[u8], line: &str) -> bool {
    let text = String::from_utf8_lossy(text);
    let text = text.trim_start_matches('\u{feff}');
    match settings(text) {
        Some(settings) => (RUN_FROM.iter())
            .filter_map(|place| settings.get(place))
            .any(|entries| ran(entries, line)),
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

/// Whether the member `key` of a handler is what a host runs, by the hosts' own documentation: its command, one system's form
/// of it, and what they are given. Any other is read and not run: a message, a prompt, an address.
fn is_run(key: &str) -> bool {
    key.starts_with("command")
        || ["args", "bash", "powershell", "windows", "linux", "osx"].contains(&key)
}

/// Whether the member `key` holds no handler: what an entry is for, what a program or an address is given, a comment (`_note`,
/// `//`).
fn holds_none(key: &str) -> bool {
    ["matcher", "if", "env", "headers", "input"].contains(&key)
        || !key.starts_with(char::is_alphanumeric)
}

/// Whether a handler in `value` runs `line`. One of another type than `command` runs none; one of no type is Cursor's.
fn ran(value: &Value, line: &str) -> bool {
    match value {
        Value::Object(members) => {
            (members.get("type").and_then(Value::as_str)).is_none_or(|kind| kind == "command")
                && (members.iter()).any(|(key, value)| match is_run(key) {
                    true => said(value, line),
                    false => !holds_none(key) && ran(value, line),
                })
        }
        Value::Array(items) => items.iter().any(|item| ran(item, line)),
        _ => false,
    }
}

/// Whether `value`, what a handler runs, says `line` in any of its strings.
fn said(value: &Value, line: &str) -> bool {
    match value {
        Value::Object(members) => members.values().any(|value| said(value, line)),
        Value::Array(items) => items.iter().any(|item| said(item, line)),
        Value::String(text) => text.contains(line),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_run_where_the_host_runs_from_and_only_named_elsewhere() {
        const LINE: &str = "specforge hook a.b ";
        for (text, run) in [
            (
                r#"{"hooks": [{"x": {"command": "specforge hook a.b -x"}}]}"#,
                true,
            ),
            (
                r#"{"hooks": [{"commandWindows": "specforge hook a.b -x"}]}"#,
                true,
            ),
            (
                r#"{"statusLine": {"command": "specforge hook a.b -x"}}"#,
                true,
            ),
            (
                r#"{"allow": ["Bash(specforge hook a.b -x)"], "hooks": [{"command": "ls"}]}"#,
                false,
            ),
            // serde_json's private name for a raw value hides nothing beside it.
            (
                r#"{"hooks": {"$serde_json::private::RawValue": "1", "command": "specforge hook a.b -x"}}"#,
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

    /// Each `entry` of a hook, in JSON, in TOML's tables and in its inline ones.
    fn wrapped(entry: &str) -> [String; 3] {
        let value: Value = serde_json::from_str(entry).unwrap();
        let members = |line: &str| {
            let members = value.as_object().unwrap().iter();
            let members: Vec<String> = members.map(|(k, v)| format!("{k:?} = {v}")).collect();
            members.join(line)
        };
        [
            format!(r#"{{"hooks": {{"PreToolUse": [{{"hooks": [{entry}]}}]}}}}"#),
            format!(
                "[[hooks.PreToolUse]]\n[[hooks.PreToolUse.hooks]]\n{}\n",
                members("\n")
            ),
            format!("hooks = [{{ {} }}]\n", members(", ")),
        ]
    }

    /// RR24-03: what a handler runs may be a list, stand beside its program, or be a system's own.
    #[test]
    fn what_a_handler_runs_may_be_a_list_or_a_system_s_own() {
        const LINE: &str = "specforge hook a.b ";
        for (entry, run) in [
            (r#"{"command": "specforge hook a.b -x"}"#, true),
            (
                r#"{"command": ["sh", "-c", "specforge hook a.b -x"]}"#,
                true,
            ),
            (
                r#"{"command": "sh", "args": ["-c", "specforge hook a.b -x"]}"#,
                true,
            ),
            (r#"{"windows": "specforge hook a.b -x"}"#, true),
            (r#"{"bash": ["specforge hook a.b -x"]}"#, true),
            (
                r#"{"command": ["ls"], "args": ["specforge hook a.c -x"]}"#,
                false,
            ),
            (
                r#"{"command": "ls", "matcher": "Bash(specforge hook a.b -x)"}"#,
                false,
            ),
            (
                r#"{"command": "ls", "if": "Bash(specforge hook a.b -x)"}"#,
                false,
            ),
            (
                r#"{"command": "ls", "_note": "specforge hook a.b -x"}"#,
                false,
            ),
            (
                r#"{"command": "ls", "//": ["specforge hook a.b -x"]}"#,
                false,
            ),
        ] {
            for text in wrapped(entry) {
                assert_eq!(runs(text.as_bytes(), LINE), run, "{text}");
            }
        }
    }

    /// RR25-04: by the hosts' own documentation a handler runs its `command`, a system's own form of it, and their `args`, when it
    /// is of the type `command` or says none. Every other member, and every handler of another type, is read and never run.
    #[test]
    fn what_a_handler_does_not_run_guards_nothing() {
        const LINE: &str = "specforge hook a.b ";
        const RAN: [&str; 9] = [
            "command",
            "commandWindows",
            "command_windows",
            "bash",
            "powershell",
            "windows",
            "linux",
            "osx",
            "args",
        ];
        for kind in ["", r#""type": "command", "#] {
            for key in RAN {
                for value in [
                    r#""specforge hook a.b -x""#,
                    r#"["-c", "specforge hook a.b -x"]"#,
                ] {
                    for text in wrapped(&format!("{{{kind}{key:?}: {value}}}")) {
                        assert!(runs(text.as_bytes(), LINE), "{text}");
                    }
                }
            }
            for key in [
                "statusMessage",
                "prompt",
                "description",
                "url",
                "model",
                "cwd",
                "name",
                "comment",
            ] {
                for text in wrapped(&format!(
                    r#"{{{kind}"command": "ls", {key:?}: "specforge hook a.b -x"}}"#
                )) {
                    assert!(!runs(text.as_bytes(), LINE), "{text}");
                }
            }
        }
        for kind in ["prompt", "agent", "http", "mcp_tool"] {
            for key in RAN.iter().chain(&["prompt", "url", "headers", "input"]) {
                for text in wrapped(&format!(
                    r#"{{"type": {kind:?}, {key:?}: "specforge hook a.b -x"}}"#
                )) {
                    assert!(!runs(text.as_bytes(), LINE), "{text}");
                }
            }
        }
        for text in [
            r#"{"hooks": {"description": "specforge hook a.b -x", "PreToolUse": []}}"#,
            r#"{"hooks": [{"command": "ls", "env": {"command": "specforge hook a.b -x"}}]}"#,
            r#"{"hooks": [{"command": "ls", "headers": {"args": "specforge hook a.b -x"}}]}"#,
            r#"{"hooks": [{"_off": {"command": "specforge hook a.b -x"}}]}"#,
            r#"{"statusLine": {"type": "static", "command": "specforge hook a.b -x"}}"#,
        ] {
            assert!(!runs(text.as_bytes(), LINE), "{text}");
        }
        // what a system runs may stand in a table of its own
        for text in [
            r#"{"hooks": [{"windows": {"command": "specforge hook a.b -x"}}]}"#,
            r#"{"hooks": [{"command": {"osx": "specforge hook a.b -x"}}]}"#,
        ] {
            assert!(runs(text.as_bytes(), LINE), "{text}");
        }
    }

    /// What the file says of anything but its hooks runs none, whatever its member is called.
    #[test]
    fn a_line_elsewhere_in_the_settings_is_only_named() {
        const LINE: &str = "specforge hook a.b ";
        for text in [
            r#"{"permissions": {"allow": ["Bash(specforge hook a.b -x)"]}, "hooks": {}}"#,
            r#"{"env": {"command": "specforge hook a.b -x"}}"#,
            r#"{"mcpServers": {"x": {"command": "specforge hook a.b -x"}}}"#,
            r#"{"command": "specforge hook a.b -x"}"#,
            r#"{"notes": {"hooks": "specforge hook a.b -x"}}"#,
            "[mcp_servers.x]\ncommand = 'specforge hook a.b -x'\n",
            "[env]\ncommand = ['specforge hook a.b -x']\n",
        ] {
            assert!(!runs(text.as_bytes(), LINE), "{text}");
        }
    }
}
