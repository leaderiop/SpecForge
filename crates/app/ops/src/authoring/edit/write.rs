//! The value writer: the text of a field's value, in the form its declaration decides (ADR 0147, ADR 0151) and
//! laid out with the file's format configuration (ADR 0153). What it returns reads back as the value it was
//! given, or the edit is refused.

use super::{EditField, Input};
use crate::{OpError, OpErrorKind, Refusal};
use specforge_formatter::FormatConfig;
use specforge_graph::FieldValue;
use specforge_graph::field_form::{Reading, spell};
use specforge_protocol_types::{Decimal, FieldType};

/// The refusal code of an edit that does not fit the field it names.
pub const NOT_EDITABLE: &str = "not_editable";

/// An edit that does not fit its field's form, refused about `field`.
pub fn not_editable(field: EditField, message: impl Into<String>) -> Refusal<EditField> {
    OpError::new(OpErrorKind::InvalidInput, NOT_EDITABLE, message).about(field)
}

/// `text` as a string value of `key` on a line that starts with `lead`: triple-quoted (its lines at `lead` plus one
/// indent of `config`, the closing quotes at `lead`) when it holds a line break or `lead key "…"` passes the
/// configuration's `max_width`; else, or when the triple-quoted form does not read back, `"…"`.
pub fn string(key: &str, text: &str, lead: &str, config: &FormatConfig) -> String {
    let one = spell::quoted(text);
    if !text.contains('\n') && lead.len() + key.len() + 1 + one.len() <= config.max_width {
        return one;
    }
    let pad = format!("{lead}{}", config.indent_str());
    let body: Vec<String> = text
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("{pad}{line}")
            }
        })
        .collect();
    let triple = format!("\"\"\"\n{}\n{lead}\"\"\"", body.join("\n"));
    if reads_back(key, &triple, lead, &Expect::Text(text)) {
        triple
    } else {
        one
    }
}

/// What a written value must read back as.
enum Expect<'a> {
    Text(&'a str),
    Items(&'a [String]),
    Any,
}

/// Whether `key <written>` on a line that starts with `lead` parses, without error, to one field holding `expect`.
fn reads_back(key: &str, written: &str, lead: &str, expect: &Expect<'_>) -> bool {
    let lead = if lead.is_empty() { "  " } else { lead };
    let source = format!("probe probe_entity \"T\" {{\n{lead}{key} {written}\n}}\n");
    let file = specforge_parser::parse(&source, "probe.spec");
    let [entity] = file.entities.as_slice() else {
        return false;
    };
    let [entry] = entity.fields.entries() else {
        return false;
    };
    if !file.errors.is_empty() || entry.key.as_str() != key {
        return false;
    }
    match (expect, &entry.value) {
        (Expect::Text(text), FieldValue::String(read)) => read == text,
        (Expect::Items(items), FieldValue::List(read)) => {
            read.len() == items.len() && read.iter().zip(*items).all(|(r, i)| &r.text == i)
        }
        (Expect::Any, _) => true,
        _ => false,
    }
}

/// `[a, b]` of the already written `items`.
pub fn list(items: &[String]) -> String {
    format!("[{}]", items.join(", "))
}

pub(super) fn one<'i>(
    input: &'i Input,
    key: &str,
    what: &str,
) -> Result<&'i str, Refusal<EditField>> {
    match input {
        Input::One(text) => Ok(text),
        Input::Many(items) if items.len() == 1 => Ok(&items[0]),
        Input::Number(_) | Input::Bool(_) => Err(not_editable(
            EditField::Value,
            format!("'{key}' takes text; give a string, not a number or a boolean"),
        )),
        _ => Err(not_editable(
            EditField::Value,
            format!("'{key}' takes one {what}; give a single value"),
        )),
    }
}

/// `n` as an integer when it is a float with no fraction (`42.0`) within the range a float holds exactly.
fn whole(n: &serde_json::Number) -> Option<i64> {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    n.as_f64()
        .filter(|f| f.fract() == 0.0 && f.abs() <= EXACT)
        .map(|f| f as i64)
}

/// The text of a scalar `input` for a field of `field_type`: an integer field takes a JSON whole number, a number
/// field a JSON number written as its decimal (ADR 0361) and a bool field a JSON boolean, as a block member does
/// (ADR 0311); any other field takes what [`one`] takes, a number field's word kept as given.
fn scalar<'i>(
    input: &'i Input,
    key: &str,
    field_type: FieldType,
    what: &str,
) -> Result<std::borrow::Cow<'i, str>, Refusal<EditField>> {
    use std::borrow::Cow;
    match (field_type, input) {
        (FieldType::Integer, Input::Number(n)) => match n.as_i64().or_else(|| whole(n)) {
            Some(whole) => Ok(Cow::Owned(whole.to_string())),
            None => Err(not_editable(
                EditField::Value,
                format!("'{key}' takes a whole number"),
            )),
        },
        (FieldType::Number, Input::Number(n)) => Decimal::from_json(n)
            .map(|d| Cow::Owned(d.to_string()))
            .map_err(|e| not_editable(EditField::Value, format!("'{key}' takes a number: {e}"))),
        (FieldType::Bool, Input::Bool(b)) => Ok(Cow::Owned(b.to_string())),
        _ => one(input, key, what).map(Cow::Borrowed),
    }
}

/// The items `input` gives a list field of `field_type`: a reference list's items are split at commas wherever
/// they stand (one text or several; an entity id holds no comma), a string list's are taken whole.
pub(super) fn items_given(
    input: &Input,
    key: &str,
    field_type: FieldType,
) -> Result<Vec<String>, Refusal<EditField>> {
    debug_assert!(matches!(
        field_type,
        FieldType::ReferenceList | FieldType::StringList | FieldType::EnumList
    ));
    let split = field_type == FieldType::ReferenceList;
    let texts: &[String] = match input {
        Input::Many(items) => items,
        Input::One(text) => std::slice::from_ref(text),
        Input::Entries(_)
        | Input::Block(_)
        | Input::Blocks(_)
        | Input::Number(_)
        | Input::Bool(_) => {
            return Err(not_editable(
                EditField::Value,
                format!("'{key}' is a list; give its items"),
            ));
        }
    };
    Ok(if split {
        texts
            .iter()
            .flat_map(|text| text.split(','))
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect()
    } else {
        texts.to_vec()
    })
}

/// The text after `key ` on a line that starts with `lead` (the key line's leading whitespace as it stands once the
/// block is formatted), laid out with `config` (the file's format configuration; a multi-line value carries its own
/// line breaks), for `input` as the field read as `reading` takes it. `Unrecognized` and `Undeclared` are the
/// caller's refusal (`unknown_field`); the writer reports them as not editable.
pub fn written(
    reading: Reading<'_>,
    key: &str,
    input: &Input,
    lead: &str,
    config: &FormatConfig,
) -> Result<String, Refusal<EditField>> {
    let items: Vec<String>;
    let (text, expect) = match reading {
        Reading::Unrecognized | Reading::Undeclared => {
            return Err(not_editable(
                EditField::Field,
                format!("'{key}' is not a field of this kind"),
            ));
        }
        Reading::Member => {
            let text = one(input, key, "type")?;
            let text = if reads_back(key, text, lead, &Expect::Any) {
                text.to_string()
            } else {
                spell::quoted(text)
            };
            (text, Expect::Any)
        }
        Reading::Declared(form) => match form.field_type() {
            FieldType::String => {
                let text = one(input, key, "text")?;
                (string(key, text, lead, config), Expect::Text(text))
            }
            FieldType::Identifier
            | FieldType::Enum
            | FieldType::Integer
            | FieldType::Number
            | FieldType::Bool
            | FieldType::Date
            | FieldType::Reference => {
                let what = match form.field_type() {
                    FieldType::Integer => "integer",
                    FieldType::Number => "number",
                    FieldType::Bool => "boolean",
                    FieldType::Date => "date",
                    FieldType::Reference => "id",
                    _ => "word",
                };
                (
                    spell::value(form, &scalar(input, key, form.field_type(), what)?),
                    Expect::Any,
                )
            }
            FieldType::ReferenceList => {
                items = items_given(input, key, FieldType::ReferenceList)?;
                let written: Vec<String> = items.iter().map(|i| spell::value(form, i)).collect();
                (list(&written), Expect::Items(&items))
            }
            FieldType::StringList | FieldType::EnumList => {
                items = items_given(input, key, form.field_type())?;
                let written: Vec<String> = items.iter().map(|i| spell::value(form, i)).collect();
                (list(&written), Expect::Items(&items))
            }
            FieldType::Block => return block(key, input, lead, config),
            FieldType::BlockList => {
                return Err(not_editable(
                    EditField::Value,
                    format!("'{key}' is a block list: edit its items with append, remove and set"),
                ));
            }
        },
    };
    if reads_back(key, &text, lead, &expect) {
        Ok(text)
    } else {
        Err(unreadable(key))
    }
}

fn unreadable(key: &str) -> Refusal<EditField> {
    not_editable(
        EditField::Value,
        format!("the value for '{key}' cannot be written so that it reads back unchanged"),
    )
}

fn block(
    key: &str,
    input: &Input,
    lead: &str,
    config: &FormatConfig,
) -> Result<String, Refusal<EditField>> {
    let Input::Entries(entries) = input else {
        return Err(not_editable(
            EditField::Value,
            format!("'{key}' is a block; give its entries as name: text"),
        ));
    };
    if entries.is_empty() {
        return Err(not_editable(
            EditField::Value,
            format!("'{key}' needs at least one entry"),
        ));
    }
    let pad = format!("{lead}{}", config.indent_str());
    let lines: Vec<String> = entries
        .iter()
        .map(|(name, text)| format!("{pad}{name} {}", string(name, text, &pad, config)))
        .collect();
    let text = format!("{{\n{}\n{lead}}}", lines.join("\n"));
    if reads_back(key, &text, lead, &Expect::Any) {
        Ok(text)
    } else {
        Err(unreadable(key))
    }
}

#[cfg(test)]
mod tests;
