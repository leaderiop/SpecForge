//! A prompt's arguments (ADR 0291): read by each argument's field type, admitted by the field form every other value
//! of that type is admitted by, and sent to the export as typed JSON. A reference is resolved by the graph and sent as
//! its full path. Both surfaces read through here: MCP's named arguments (every value a string, or any JSON value for
//! `specforge.prompt`) and the command line's words.

use serde_json::{Map, Value};
use specforge_common::remedy::{Data, Declared, Values};
use specforge_graph::{FieldForm, Found};
use specforge_protocol_types::command_args::option_name;
use specforge_protocol_types::{FieldType, PromptArgDescriptor};

use crate::view::{self, ProjectView};
use crate::{OpError, OpErrorKind};

/// The arguments a caller gave.
pub enum PromptArgs<'a> {
    /// By declared name.
    Named(&'a Map<String, Value>),
    /// The command line's words, or a `$ARGUMENTS` string split by [`words`]: a required argument that is not a
    /// flag (or an optional subject)
    /// is positional, in declaration order; the others are `--<name> <value>`; a bool is `--<name>`. The words no
    /// positional slot takes are the `rest` argument's, joined by one space.
    Words(&'a [String]),
}

/// Marks a word that was quoted and starts with `--`: it is a value, never an option. Stripped by [`named`].
const QUOTED: char = '\u{1}';

/// `text` as words: split at spaces, a double-quoted run is one word (a quoted word starting `--` is a value, not an
/// option). An unterminated quote is `invalid_input`.
pub fn words(text: &str) -> Result<Vec<String>, OpError> {
    let (mut out, mut word, mut quoted, mut started, mut was_quoted) =
        (Vec::new(), String::new(), false, false, false);
    let mut finish = |word: &mut String, was_quoted: &mut bool| {
        let mut done = std::mem::take(word);
        if std::mem::take(was_quoted) && done.starts_with("--") {
            done.insert(0, QUOTED);
        }
        out.push(done);
    };
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
                was_quoted = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    finish(&mut word, &mut was_quoted);
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if quoted {
        return Err(bad("arguments", "a double quote is not closed"));
    }
    if started {
        finish(&mut word, &mut was_quoted);
    }
    Ok(out)
}

/// What a refused argument's error says: the argument, by its name (data a later call names, D-29(3)).
fn argument(name: &str) -> std::collections::BTreeMap<&'static str, Data<&str>> {
    std::collections::BTreeMap::from([("argument", Data(name))])
}

fn bad(name: &str, message: impl std::fmt::Display) -> OpError {
    OpError::new(
        OpErrorKind::InvalidInput,
        "invalid_input",
        format!("argument '{name}': {message}"),
    )
    .with_data(&argument(name))
}

fn field_type(arg: &PromptArgDescriptor) -> FieldType {
    FieldType::parse(&arg.field_type).unwrap_or(FieldType::String)
}

/// The words, by the name of the argument each gives.
fn named(
    args: &[PromptArgDescriptor],
    subject: Option<&str>,
    words: &[String],
) -> Result<Map<String, Value>, OpError> {
    // The subject is positional even when optional (ADR 0314).
    let positional: Vec<&PromptArgDescriptor> = args
        .iter()
        .filter(|a| {
            (a.required && field_type(a) != FieldType::Bool) || subject == Some(a.name.as_str())
        })
        .collect();
    let (mut given, mut next, mut options) = (Map::new(), 0, true);
    let value_of =
        |word: &str| Value::String(word.strip_prefix(QUOTED).unwrap_or(word).to_string());
    // The words no slot takes, for the free-text tail (ADR 0314).
    let tail = args.iter().find(|a| a.rest);
    let mut tail_words: Vec<&str> = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let long = word.strip_prefix("--").filter(|_| options);
        if word == "--" && options {
            options = false;
            continue;
        }
        let Some(long) = long else {
            let Some(arg) = positional.get(next) else {
                if tail.is_none() {
                    return Err(bad(word, "no positional argument takes this word"));
                }
                tail_words.push(word.strip_prefix(QUOTED).unwrap_or(word));
                continue;
            };
            next += 1;
            given.insert(arg.name.clone(), value_of(word));
            continue;
        };
        let (long, attached) = match long.split_once('=') {
            Some((long, value)) => (long, Some(value)),
            None => (long, None),
        };
        let arg = args
            .iter()
            .find(|a| option_name(&a.name) == long)
            .ok_or_else(|| bad(long, "no such option"))?;
        let value = if field_type(arg) == FieldType::Bool && attached.is_none() {
            Value::Bool(true)
        } else if let Some(value) = attached {
            value_of(value)
        } else {
            let value = words
                .next()
                .ok_or_else(|| bad(&arg.name, "the option takes a value"))?;
            value_of(value)
        };
        if given.insert(arg.name.clone(), value).is_some() {
            return Err(bad(&arg.name, "given twice"));
        }
    }
    if let Some(tail) = tail.filter(|_| !tail_words.is_empty())
        && given
            .insert(tail.name.clone(), Value::String(tail_words.join(" ")))
            .is_some()
    {
        return Err(bad(&tail.name, "given twice"));
    }
    Ok(given)
}

/// `value` as a `field_type` argument: a string is read as the type's written form (`"2"` an integer, `"true"` a
/// bool, `"a,b"` a list); a JSON value of the type is itself. Anything else is left for the form to refuse.
fn typed(field_type: FieldType, value: &Value) -> Value {
    let Value::String(text) = value else {
        return value.clone();
    };
    match field_type {
        FieldType::Integer => text
            .trim()
            .parse::<i64>()
            .map_or_else(|_| value.clone(), Value::from),
        FieldType::Bool => match text.as_str() {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => value.clone(),
        },
        t if t.is_list() => Value::Array(
            text.split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(|item| Value::String(item.to_string()))
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// `spelling` as the full path of an entity of one of `kinds`.
fn resolved(
    view: &ProjectView<'_>,
    arg: &PromptArgDescriptor,
    kinds: &[String],
    spelling: &str,
) -> Result<String, OpError> {
    let around = |e: OpError| {
        e.prefixed(format!("argument '{}': ", arg.name))
            .with_data(&argument(&arg.name))
    };
    let path = match view.graph().find(spelling) {
        Found::One(path) => path.to_string(),
        Found::Ambiguous(paths) => return Err(around(view::ambiguous(spelling, &paths))),
        Found::Mistyped(_) | Found::None(_) => {
            return Err(around(view::not_found(view.graph(), spelling)));
        }
    };
    let kind = view.graph().node(&path).map(|n| n.kind.raw.to_string());
    match kind {
        Some(kind) if !kinds.is_empty() && !kinds.contains(&kind) => Err(bad(
            &arg.name,
            format!("'{spelling}' is a {kind}, not a {}", kinds.join(" or ")),
        )),
        _ => Ok(path),
    }
}

/// The arguments the export is sent: each declared argument given or defaulted, read by its type, admitted by its
/// form, a reference as its full path. An undeclared name, a value its form refuses and a missing required argument
/// are `invalid_input` about that argument; an unknown entity is `entity_not_found`. An absent optional argument is
/// absent.
pub fn read(
    view: &ProjectView<'_>,
    declared: &[PromptArgDescriptor],
    subject: Option<&str>,
    given: PromptArgs<'_>,
) -> Result<Map<String, Value>, OpError> {
    let given = match given {
        PromptArgs::Named(map) => map.clone(),
        PromptArgs::Words(words) => named(declared, subject, words)?,
    };
    if let Some(unknown) = given
        .keys()
        .find(|k| !declared.iter().any(|a| a.name == **k))
    {
        return Err(bad(unknown, "the prompt declares no such argument"));
    }
    let mut sent = Map::new();
    for arg in declared {
        // A client sends null or "" for a field it left unfilled: that is no value.
        let unfilled = |v: &&Value| !matches!(v, Value::Null) && !(!arg.required && *v == "");
        let default = arg.declared_default();
        let Some(value) = given
            .get(&arg.name)
            .filter(unfilled)
            .or(default.as_ref().map(Declared::exact))
        else {
            if arg.required {
                return Err(bad(&arg.name, "it is required"));
            }
            continue;
        };
        let kind = field_type(arg);
        let kinds: Vec<String> = arg
            .target_kind
            .iter()
            .flat_map(|k| k.split('|').map(|k| k.trim().to_string()))
            .collect();
        let allowed = arg.allowed().into_iter().map(Declared::into_exact);
        let allowed: Vec<String> = allowed.collect();
        let not_sent = specforge_common::credential_shape::not_sent(&allowed.join("\n"));
        let form = FieldForm::new(kind, allowed)
            .targeting_any(&kinds)
            .bounded(arg.minimum, arg.maximum);
        let value = typed(kind, value);
        form.admit_json(&value).map_err(|r| {
            let why = r
                .suggestion
                .unwrap_or_else(|| format!("not a {}", arg.field_type));
            bad(&arg.name, why + not_sent)
        })?;
        let value = match (&value, kind) {
            (Value::String(s), FieldType::Reference) => {
                Value::String(resolved(view, arg, &kinds, s)?)
            }
            (Value::Array(items), FieldType::ReferenceList) => Value::Array(
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| resolved(view, arg, &kinds, s).map(Value::String))
                    .collect::<Result<_, _>>()?,
            ),
            _ => value,
        };
        sent.insert(arg.name.clone(), value);
    }
    Ok(sent)
}
