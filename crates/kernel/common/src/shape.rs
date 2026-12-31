//! A type's JSON shape: the JSON Schema of what its `Serialize` writes (ADR
//! 0048).
//!
//! `#[derive(Shape)]` sits beside `#[derive(Serialize)]` and reads the same
//! fields and serde attributes, so the schema follows the serialization. A
//! hand-written `impl Shape` sits only beside a hand-written `Serialize` (a
//! scalar such as [`Sym`](crate::Sym)) or a value whose type is defined
//! elsewhere (`FieldType`'s names).
//!
//! A type deriving `#[shape(define)]` is a *named shape*: a document defines
//! it once, under its root's `$defs`, and every place that holds it refers to
//! it as `{"$ref": "#/$defs/<name>"}`. Every other subschema is inline, and a
//! document's root is always its type's own body (ADR 0051). The schemas are the subset
//! [`violations`] checks: `type`, `enum`, `properties`, `required`,
//! `additionalProperties`, `items`, `oneOf`, `anyOf`, `minimum`, `maximum`, `uniqueItems`, and, for the
//! documents it checks, `$ref` to a definition of the same document. They
//! carry no `description`, `title` or `$schema`.

mod check;

use std::any::TypeId;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

pub use check::{unchecked_keywords, violations, written_violations};
pub use serde_json::Value;
use serde_json::{Map, json};
pub use specforge_shape_macros::Shape;

/// The JSON Schema of the JSON a type serializes as.
pub trait Shape {
    /// The name a document defines this type under (`$defs/<NAME>`): `Some`
    /// for a named shape (`#[shape(define)]`), `None` for a type written
    /// inline wherever it appears.
    const NAME: Option<&'static str> = None;

    /// The type's own schema, the named shapes it holds referred to and
    /// defined in `defs`. An object is `{"type":"object","properties":…,
    /// "required":[…],"additionalProperties":false}` (`properties` keyed by
    /// the serialized names, `required` the keys always written); an array
    /// `{"type":"array","items":…}`; a closed set of names
    /// `{"type":"string","enum":[…]}`; a union `{"oneOf":[…]}`, with
    /// `"type":"object"` when every branch is an object.
    fn body(defs: &mut Definitions) -> Value;

    /// What a place holding this type writes: a named shape's reference
    /// ([`Definitions::reference`]), any other type's body.
    fn schema(defs: &mut Definitions) -> Value {
        match Self::NAME {
            Some(name) => defs.reference::<Self>(name),
            None => Self::body(defs),
        }
    }
}

/// A type that serializes as a JSON object: what an MCP outputSchema's root
/// must be. The derive implements it for a struct with named fields, a
/// `#[serde(tag = …)]` enum and an untagged enum whose variants are objects.
pub trait Object: Shape {}

/// The named shapes one document defines, in name order.
#[derive(Debug, Default)]
pub struct Definitions {
    defined: BTreeMap<&'static str, Definition>,
}

#[derive(Debug)]
struct Definition {
    /// `std::any::type_name` of the type defined under the name: two types
    /// under one name is a SpecForge bug.
    type_name: &'static str,
    /// `None` while the body is built: a reference met then is recursive.
    body: Option<Value>,
}

impl Definitions {
    /// `{"$ref": "#/$defs/<name>"}`, first defining `T` under `name` when
    /// this document has not: its body is built once, and a reference met
    /// while it is built (a recursive type) is the same reference.
    ///
    /// # Panics
    /// When another type is already defined under `name` (a SpecForge bug,
    /// caught by every test that builds a document holding both).
    pub fn reference<T: Shape + ?Sized>(&mut self, name: &'static str) -> Value {
        let type_name = std::any::type_name::<T>();
        match self.defined.get(name) {
            Some(found) => assert_eq!(
                found.type_name, type_name,
                "SpecForge bug: two shapes are named {name}"
            ),
            None => {
                self.defined.insert(
                    name,
                    Definition {
                        type_name,
                        body: None,
                    },
                );
                let body = T::body(self);
                self.defined.get_mut(name).expect("inserted above").body = Some(body);
            }
        }
        json!({ "$ref": format!("#/$defs/{name}") })
    }

    /// The body `schema` refers to, when it is a reference this document
    /// defines (and has finished building); `schema` itself otherwise.
    pub fn resolve<'v>(&'v self, schema: &'v Value) -> &'v Value {
        schema
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|reference| reference.strip_prefix("#/$defs/"))
            .and_then(|name| self.defined.get(name))
            .and_then(|definition| definition.body.as_ref())
            .unwrap_or(schema)
    }

    /// `root` with this document's definitions under `$defs` (no `$defs`
    /// when there are none): what [`build`] returns, for a document whose
    /// root is narrowed after it is derived.
    pub fn finish(self, mut root: Value) -> Value {
        if let (Some(object), Some(defined)) = (root.as_object_mut(), self.into_value()) {
            object.insert("$defs".into(), defined);
        }
        root
    }

    /// The definitions as the `$defs` object; `None` when there are none.
    fn into_value(self) -> Option<Value> {
        if self.defined.is_empty() {
            return None;
        }
        Some(Value::Object(
            self.defined
                .into_iter()
                .map(|(name, definition)| {
                    (
                        name.to_string(),
                        definition.body.expect("every definition is finished"),
                    )
                })
                .collect(),
        ))
    }
}

/// `T`'s JSON Schema document: `T`'s body at the root and, under `$defs`,
/// every named shape it reaches (no `$defs` key when it reaches none). A
/// fresh build each call; [`document`] keeps one per type.
pub fn build<T: Shape + ?Sized>() -> Value {
    let mut defs = Definitions::default();
    let root = T::body(&mut defs);
    defs.finish(root)
}

/// `T`'s document ([`build`]), built on first use and kept for the life of
/// the process: what a tool lists as its outputSchema and checks every reply
/// against (ADR 0051). Keyed by `TypeId`; a race builds twice and keeps one.
/// The kept documents are leaked, bounded by the number of reply types.
pub fn document<T: Shape + ?Sized + 'static>() -> &'static Value {
    static DOCUMENTS: Mutex<BTreeMap<TypeId, &'static Value>> = Mutex::new(BTreeMap::new());
    let key = TypeId::of::<T>();
    let lock = || DOCUMENTS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = lock().get(&key) {
        return found;
    }
    // Built outside the lock: a build is pure and may take a while (query).
    let built: &'static Value = Box::leak(Box::new(build::<T>()));
    lock().entry(key).or_insert(built)
}

/// `schema` or `null`: `"type": [t, "null"]` for a plain scalar type, else
/// `{"anyOf": [schema, {"type": "null"}]}`. What an `Option` serialized
/// without `skip_serializing_if` is.
pub fn nullable(schema: Value) -> Value {
    let plain_scalar = matches!(
        schema.get("type").and_then(Value::as_str),
        Some("string" | "boolean" | "integer" | "number")
    ) && schema.get("enum").is_none()
        && schema.get("oneOf").is_none()
        && schema.get("anyOf").is_none();
    if plain_scalar {
        let mut schema = schema;
        let scalar = schema["type"].take();
        schema["type"] = json!([scalar, "null"]);
        return schema;
    }
    json!({ "anyOf": [schema, { "type": "null" }] })
}

/// `{"type": "string", "enum": names}`: a closed set of names, from the one
/// place that lists them (an option table's `names()`, ADR 0027).
pub fn names<'n>(names: impl IntoIterator<Item = &'n str>) -> Value {
    json!({ "type": "string", "enum": names.into_iter().collect::<Vec<_>>() })
}

/// `{"type": "array", "items": items}`.
pub fn array(items: Value) -> Value {
    json!({ "type": "array", "items": items })
}

/// A closed object: `properties` under their serialized names, `required`
/// the keys always written.
#[doc(hidden)]
pub fn object(properties: Vec<(&'static str, Value)>, required: Vec<&'static str>) -> Value {
    let mut schema = Map::new();
    schema.insert("type".into(), json!("object"));
    schema.insert(
        "properties".into(),
        Value::Object(
            properties
                .into_iter()
                .map(|(name, property)| (name.to_string(), property))
                .collect(),
        ),
    );
    if !required.is_empty() {
        schema.insert("required".into(), json!(required));
    }
    schema.insert("additionalProperties".into(), json!(false));
    Value::Object(schema)
}

/// `inner`'s fields are `into`'s own (`#[serde(flatten)]`). `inner` is a
/// body, never a reference. Its properties and required keys merge in; a map
/// (an object open to any key) opens `into` (to the map's value schema, or to
/// any value); a union distributes over its branches, a branch that is a
/// reference merged as the body it names (ADR 0051).
#[doc(hidden)]
pub fn flatten(into: &mut Value, inner: Value, defs: &Definitions) {
    let inner = defs.resolve(&inner).clone();
    // `into` is already a union: every branch takes the field.
    if let Some(Value::Array(branches)) = into.get_mut("oneOf") {
        for branch in branches {
            flatten(branch, inner.clone(), defs);
        }
        return;
    }
    // `inner` is a union: `into` becomes one, each branch merged with
    // `into`'s own fields.
    if let Some(Value::Array(branches)) = inner.get("oneOf") {
        let merged = branches
            .iter()
            .map(|branch| {
                let mut object = into.clone();
                flatten(&mut object, branch.clone(), defs);
                object
            })
            .collect();
        *into = one_of(merged, defs);
        return;
    }
    let (Some(target), Some(source)) = (into.as_object_mut(), inner.as_object()) else {
        return;
    };
    if let Some(properties) = source.get("properties").and_then(Value::as_object) {
        let entry = target
            .entry("properties")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(entry) = entry {
            entry.extend(properties.clone());
        }
    }
    if let Some(Value::Array(required)) = source.get("required") {
        let entry = target
            .entry("required")
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(entry) = entry {
            entry.extend(required.clone());
        }
    }
    match source.get("additionalProperties") {
        // A map: the object takes any key (of the map's value schema).
        Some(Value::Bool(false)) | None if source.get("properties").is_some() => {}
        Some(Value::Object(values)) if !values.is_empty() => {
            target.insert("additionalProperties".into(), Value::Object(values.clone()));
        }
        _ => {
            target.remove("additionalProperties");
        }
    }
}

/// `{"oneOf": branches}`, typed `object` when every branch is one (decided
/// from the branches, not from the syntax of the type they came from; a
/// reference is one when the body it names is).
#[doc(hidden)]
pub fn one_of(branches: Vec<Value>, defs: &Definitions) -> Value {
    let objects = branches
        .iter()
        .all(|branch| defs.resolve(branch).get("type") == Some(&json!("object")));
    if objects {
        json!({ "type": "object", "oneOf": branches })
    } else {
        json!({ "oneOf": branches })
    }
}

// ── the types serde_json and std define ─────────────────────────────────────

macro_rules! scalar {
    ($schema:expr => $($ty:ty),+ $(,)?) => {$(
        impl Shape for $ty {
            fn body(_defs: &mut Definitions) -> Value {
                $schema
            }
        }
    )+};
}

scalar!(json!({"type": "string"}) => String, str, Cow<'_, str>, PathBuf, Path);
scalar!(json!({"type": "boolean"}) => bool);
scalar!(json!({"type": "integer", "minimum": 0}) => u8, u16, u32, u64, usize);
scalar!(json!({"type": "integer"}) => i8, i16, i32, i64, isize);
scalar!(json!({"type": "number"}) => f32, f64, serde_json::Number);

impl<T: Shape> Shape for Option<T> {
    fn body(defs: &mut Definitions) -> Value {
        nullable(T::schema(defs))
    }
}

impl<T: Shape> Shape for Vec<T> {
    fn body(defs: &mut Definitions) -> Value {
        array(T::schema(defs))
    }
}

impl<T: Shape> Shape for [T] {
    fn body(defs: &mut Definitions) -> Value {
        array(T::schema(defs))
    }
}

impl<T: Shape> Shape for BTreeSet<T> {
    fn body(defs: &mut Definitions) -> Value {
        array(T::schema(defs))
    }
}

impl<T: Shape> Shape for HashSet<T> {
    fn body(defs: &mut Definitions) -> Value {
        array(T::schema(defs))
    }
}

/// A map: an object open to any key, its values of one schema.
fn map_of(values: Value) -> Value {
    match values.as_object() {
        Some(any) if any.is_empty() => json!({"type": "object"}),
        _ => json!({"type": "object", "additionalProperties": values}),
    }
}

impl<V: Shape> Shape for BTreeMap<String, V> {
    fn body(defs: &mut Definitions) -> Value {
        map_of(V::schema(defs))
    }
}

impl<V: Shape> Shape for HashMap<String, V> {
    fn body(defs: &mut Definitions) -> Value {
        map_of(V::schema(defs))
    }
}

impl Shape for Map<String, Value> {
    fn body(_defs: &mut Definitions) -> Value {
        json!({"type": "object"})
    }
}

/// Any value: an open value (content an extension defines).
impl Shape for Value {
    fn body(_defs: &mut Definitions) -> Value {
        json!({})
    }
}

impl<T: Shape + ?Sized> Shape for &T {
    const NAME: Option<&'static str> = T::NAME;

    fn body(defs: &mut Definitions) -> Value {
        T::body(defs)
    }

    fn schema(defs: &mut Definitions) -> Value {
        T::schema(defs)
    }
}

impl<T: Shape + ?Sized> Shape for Box<T> {
    const NAME: Option<&'static str> = T::NAME;

    fn body(defs: &mut Definitions) -> Value {
        T::body(defs)
    }

    fn schema(defs: &mut Definitions) -> Value {
        T::schema(defs)
    }
}

impl<T: Shape + ?Sized> Shape for Arc<T> {
    const NAME: Option<&'static str> = T::NAME;

    fn body(defs: &mut Definitions) -> Value {
        T::body(defs)
    }

    fn schema(defs: &mut Definitions) -> Value {
        T::schema(defs)
    }
}

impl<T: Object + ?Sized> Object for &T {}

impl<T: Object + ?Sized> Object for Box<T> {}

impl<T: Object + ?Sized> Object for Arc<T> {}

/// An interned symbol serializes as its string.
impl Shape for crate::Sym {
    fn body(_defs: &mut Definitions) -> Value {
        json!({"type": "string"})
    }
}

/// A field type serializes as its wire name.
impl Shape for specforge_protocol_types::FieldType {
    fn body(_defs: &mut Definitions) -> Value {
        names(Self::ALL.iter().map(|t| t.as_str()))
    }
}

/// A coverage status as serde writes it (`covered`, `partial`, `uncovered`,
/// `exempt`, `not_testable`): the `coverage_status` an export node carries.
impl Shape for crate::coverage::Status {
    fn body(_defs: &mut Definitions) -> Value {
        use crate::coverage::Status;
        // Every variant, in declaration order; the match stops compiling when
        // one is added, so the list cannot fall behind.
        let every = |status: Status| match status {
            Status::Covered
            | Status::Partial
            | Status::Uncovered
            | Status::Exempt
            | Status::NotTestable => status,
        };
        let written: Vec<String> = [
            Status::Covered,
            Status::Partial,
            Status::Uncovered,
            Status::Exempt,
            Status::NotTestable,
        ]
        .map(every)
        .iter()
        .map(|status| match serde_json::to_value(status) {
            Ok(Value::String(name)) => name,
            other => unreachable!("a coverage status is written as a name: {other:?}"),
        })
        .collect();
        names(written.iter().map(String::as_str))
    }
}
