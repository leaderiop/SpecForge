//! A value an extension declares for what acts on it (D-34(1), the owner's "Exact values, strict names"): a program's
//! argument, a default, an allowed value, a preset's settings, a config file's template, a schema. It is held as it was
//! declared, line breaks and all, so the program or the guest gets what its author wrote; and it is typed [`Declared`],
//! so a place that shows one says how. It has no `Display`, `Debug` or `Serialize` and is no `&str`: what acts on it
//! takes [`Declared::exact`], what shows it [`Declared::printable`], which masks and then escapes. Each of these fails
//! to compile:
//!
//! ```compile_fail,E0277
//! let value = specforge_common::remedy::Declared::new(String::from("a\nb"));
//! let line = format!("use {value}");
//! ```
//!
//! ```compile_fail,E0277
//! let value = specforge_common::remedy::Declared::new(String::from("a\nb"));
//! let line = format!("use {value:?}");
//! ```
//!
//! ```compile_fail,E0277
//! let value = specforge_common::remedy::Declared::new(String::from("a\nb"));
//! let json = serde_json::to_string(&value);
//! ```
//!
//! ```compile_fail,E0308
//! let value = specforge_common::remedy::Declared::new(String::from("a\nb"));
//! specforge_common::remedy::exact(&value);
//! ```
//!
//! ```compile_fail,E0616
//! let value = specforge_common::remedy::Declared::new(String::from("a\nb"));
//! let text = value.0;
//! ```
//!
//! The protocol's descriptors hold these members as plain strings: [`Values`] is where the host reads them, and a test
//! of the CLI (`tests/printed_text/`) finds a host crate that reads one by its field.

use serde_json::Value;
use specforge_protocol_types::{
    CommandArgDescriptor, CommandArgType, FieldDescriptor, HandshakeResponse, McpToolDescriptor,
    PromptArgDescriptor, SettingDescriptor,
};

use super::Escaped;

/// A value an extension declares, held as it was declared and shown only by a named door (the module's docs).
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Declared<T = String>(T);

impl<T> Declared<T> {
    /// `value` as it was declared.
    pub fn new(value: T) -> Self {
        Declared(value)
    }

    /// The value as it was declared, for what acts on it: a program, a guest, a comparison, an exact document.
    pub fn exact(&self) -> &T {
        &self.0
    }

    pub fn into_exact(self) -> T {
        self.0
    }
}

impl Declared {
    /// The value in a line a person reads: the display door ([`super::printable`]).
    pub fn printable(&self) -> Escaped {
        super::printable(&self.0)
    }
}

impl Declared<Value> {
    /// The value in a line a person reads: a text as itself, anything else as its JSON, through the display door.
    pub fn printable(&self) -> Escaped {
        match &self.0 {
            Value::String(text) => super::printable(text),
            other => super::printable(&other.to_string()),
        }
    }
}

/// `values` in a line a person reads: each through the display door, `a, b`.
pub fn listed(values: &[Declared]) -> String {
    let shown: Vec<String> = values.iter().map(|v| v.printable().into()).collect();
    shown.join(", ")
}

fn all(values: &[String]) -> Vec<Declared> {
    values.iter().cloned().map(Declared).collect()
}

/// The values a descriptor declares: the one place the host reads them from its fields.
pub trait Values {
    /// What an absent value counts as.
    type Default;
    fn declared_default(&self) -> Option<Declared<Self::Default>>;
    /// The values it takes; none for a type that lists none.
    fn allowed(&self) -> Vec<Declared>;
}

impl Values for FieldDescriptor {
    type Default = String;
    fn declared_default(&self) -> Option<Declared> {
        self.default_value.clone().map(Declared)
    }
    fn allowed(&self) -> Vec<Declared> {
        all(&self.enum_values)
    }
}

impl Values for SettingDescriptor {
    type Default = Value;
    fn declared_default(&self) -> Option<Declared<Value>> {
        self.default.clone().map(Declared)
    }
    fn allowed(&self) -> Vec<Declared> {
        all(&self.enum_values)
    }
}

impl Values for PromptArgDescriptor {
    type Default = Value;
    fn declared_default(&self) -> Option<Declared<Value>> {
        self.default.clone().map(Declared)
    }
    fn allowed(&self) -> Vec<Declared> {
        all(&self.enum_values)
    }
}

impl Values for CommandArgDescriptor {
    type Default = String;
    fn declared_default(&self) -> Option<Declared> {
        self.default_value.clone().map(Declared)
    }
    fn allowed(&self) -> Vec<Declared> {
        match &self.arg_type {
            CommandArgType::Enum { values } => all(values),
            _ => Vec::new(),
        }
    }
}

/// A tool's input schema and its output schema.
pub fn schemas(tool: &McpToolDescriptor) -> (Declared<Value>, Option<Declared<Value>>) {
    (
        Declared(tool.input_schema.clone()),
        tool.output_schema.clone().map(Declared),
    )
}

/// The starter `.spec` an extension offers a new project.
pub fn starter(handshake: &HandshakeResponse) -> Option<Declared> {
    handshake.starter_template.clone().map(Declared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declared_value_is_exact_to_a_program_and_shown_through_the_door() {
        let value = Declared::new("a\nghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz\u{1b}".to_string());
        assert_eq!(
            value.exact(),
            "a\nghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz\u{1b}"
        );
        assert_eq!(value.printable(), "a\\n‹masked›\\u{1b}");
        let text = Declared::new(Value::from("a\nb"));
        assert_eq!(text.printable(), "a\\nb");
        assert_eq!(
            Declared::new(serde_json::json!(["a", 1])).printable(),
            r#"["a",1]"#
        );
        assert_eq!(
            listed(&[
                Declared::new("a".to_string()),
                Declared::new("b\tc".to_string())
            ]),
            "a, b\\tc"
        );
    }
}
