//! The commands a TOML file a host runs hooks from says.

use toml_edit::{DocumentMut, Item};

/// Whether a member of this name says a command: `command`, and the one a host keeps for Windows beside it.
pub fn is_command(key: &str) -> bool {
    key.starts_with("command")
}

/// Every command `text` says, wherever its hooks stand; none when it is no TOML.
pub fn toml_commands(text: &str) -> Option<Vec<String>> {
    let toml = text.parse::<DocumentMut>().ok()?;
    let mut said = Vec::new();
    commands(toml.as_item(), &mut said);
    Some(said)
}

fn commands(item: &Item, said: &mut Vec<String>) {
    if let Some(table) = item.as_table_like() {
        for (key, item) in table.iter() {
            if is_command(key) {
                said.extend(item.as_str().map(str::to_string));
            }
            commands(item, said);
        }
    }
    for table in item.as_array_of_tables().into_iter().flatten() {
        commands(&Item::Table(table.clone()), said);
    }
    for value in item.as_array().into_iter().flatten() {
        commands(&Item::Value(value.clone()), said);
    }
}
