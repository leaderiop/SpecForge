//! What a model reads (D-27(1), D-28(1)): a reply built of typed members, each made where its value is made as what it
//! is. A member a later call or a program acts on (an id, a path, a URI, a span or a range, an edit and the text it
//! writes, a name an edit names) is [`Data`]; every other text is prose. [`for_model`] writes a reply for a model:
//! prose through the display door (each credential masked, each control and bidirectional character but a line break
//! and a tab escaped: [`super::printable_lines`]), [`Data`] exact, as the data door keeps it. Every other writer (a
//! surface's JSON, a file) writes a [`Data`] as the value it holds, so a reply's bytes for a program do not change.
//!
//! A [`super::Diff`] is a document: its header lines exact, every other line prose (D-29(1)).
//!
//! The type is the routing: no list of member names decides, so a `.spec` field named `name`, `version` or `source`
//! is prose like any other field's value, and a member that is data is exact whatever it is called. A map's key is
//! read as a string value is (D-30(2)): prose unless marked [`Data`]; a struct's field names are the code's.

use serde::ser::{self, Serialize};
use serde_json::Value;

/// The name [`Data`] serializes under as a newtype struct: [`for_model`] reads it, every other serializer writes the
/// value it holds (serde's newtype structs are transparent to serde_json).
pub(crate) const DATA: &str = "$specforge::remedy::Data";

/// serde_json's name for a raw value (its `raw_value` feature, written as a struct of this name): JSON text its maker
/// already wrote for its reader (a context pack splices the export it made for a model), kept as it is.
const RAW_VALUE: &str = "$serde_json::private::RawValue";

/// A member a later call or a program acts on, kept exact for a model (D-28(1)): an entity's id, a path, a URI, a
/// span, an edit's text, a name an edit names. Every serializer but [`for_model`]'s writes the value it holds.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Data<T>(pub T);

/// Written as the value it holds, as serde writes it for every reader but a model.
impl<T: std::fmt::Debug> std::fmt::Debug for Data<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<T> Data<T> {
    /// The value it holds.
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl Data<String> {
    /// The text it holds.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the value it holds derefs to: a `Data<String>` reads as a `str`, a `Data<Vec<T>>` as a slice.
impl<T: std::ops::Deref> std::ops::Deref for Data<T> {
    type Target = T::Target;

    fn deref(&self) -> &T::Target {
        &self.0
    }
}

impl<T> From<T> for Data<T> {
    fn from(value: T) -> Self {
        Data(value)
    }
}

impl From<&str> for Data<String> {
    fn from(value: &str) -> Self {
        Data(value.to_string())
    }
}

/// Written as the value it holds: a message a person reads takes it through the display door as it took the value.
impl<T: std::fmt::Display> std::fmt::Display for Data<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<Data<String>> for String {
    fn from(data: Data<String>) -> String {
        data.0
    }
}

impl AsRef<str> for Data<String> {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::borrow::Borrow<str> for Data<String> {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for Data<String> {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for Data<String> {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for Data<String> {
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}

impl PartialEq<Data<String>> for String {
    fn eq(&self, other: &Data<String>) -> bool {
        *self == other.0
    }
}

impl PartialEq<Data<String>> for str {
    fn eq(&self, other: &Data<String>) -> bool {
        self == other.0
    }
}

impl PartialEq<Data<String>> for &str {
    fn eq(&self, other: &Data<String>) -> bool {
        *self == other.0
    }
}

impl<T: Serialize> Serialize for Data<T> {
    fn serialize<S: ser::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_struct(DATA, &self.0)
    }
}

impl<'de, T: serde::Deserialize<'de>> serde::Deserialize<'de> for Data<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Data)
    }
}

impl<T: crate::shape::Shape> crate::shape::Shape for Data<T> {
    const NAME: Option<&'static str> = T::NAME;

    fn body(defs: &mut crate::shape::Definitions) -> Value {
        T::body(defs)
    }
}

/// A member written as [`Data`] where its type is kept (`#[serde(serialize_with = "data")]`, with the `#[shape(as =
/// …)]` its type is): a type many places build, whose members are data, says so on each member.
pub fn data<T: Serialize + ?Sized, S: ser::Serializer>(
    value: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_newtype_struct(DATA, value)
}

/// A map written with each key as [`Data`] (`#[serde(serialize_with = "data_keys")]`, with the `#[shape(as = …)]` its
/// type is): a map whose keys a later call names (a field's name, a kind, an entity's id, a path) says so where its
/// type is kept; its values as their type says.
pub fn data_keys<K: Serialize, V: Serialize, S: ser::Serializer>(
    map: &std::collections::BTreeMap<K, V>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_map(map.iter().map(|(key, value)| (Data(key), value)))
}

/// Who reads a document a surface answers with, so its maker writes it for them: a program acts on every value as
/// written (a file, a pipe, a CLI's JSON); a model reads its prose masked and its data exact ([`for_model`], D-28(1)).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reader {
    #[default]
    Program,
    Model,
}

impl Reader {
    /// `value` as this reader's JSON text: a program's as serde writes it, a model's through [`for_model`].
    pub fn json<T: Serialize + ?Sized>(self, value: &T) -> serde_json::Result<String> {
        match self {
            Reader::Program => serde_json::to_string(value),
            Reader::Model => model_text(value),
        }
    }

    /// `text` a person or a model reads as prose: a program's as written, a model's through the display door with its
    /// lines ([`super::printable_lines`]).
    pub fn prose(self, text: &str) -> String {
        match self {
            Reader::Program => text.to_string(),
            Reader::Model => super::printable_lines(text).into(),
        }
    }
}

/// `value` as a reply hands it a model: each string it holds through the display door
/// ([`super::printable_lines`]), but a string held in a [`Data`] (at any depth below it) as it is; an object's key as a
/// string value is (D-30(2)): prose, unless marked [`Data`] ([`data_keys`]). What a program reads of the same value is
/// its serialization, unchanged ([`super::json_document`]).
pub fn for_model<T: Serialize + ?Sized>(value: &T) -> serde_json::Result<Value> {
    value.serialize(Model {
        inner: serde_json::value::Serializer,
        route: Route::Prose,
    })
}

/// [`for_model`] as JSON text, its members in the order the type writes them (a struct's fields as declared), as a
/// program's text is: what a document made for a model reads ([`Reader::json`]).
fn model_text<T: Serialize + ?Sized>(value: &T) -> serde_json::Result<String> {
    let mut written = Vec::new();
    value.serialize(Model {
        inner: &mut serde_json::Serializer::new(&mut written),
        route: Route::Prose,
    })?;
    Ok(String::from_utf8(written).expect("serde_json writes UTF-8"))
}

/// How [`Model`] writes the strings below a member: prose through the display door, a [`Data`]'s (and a raw value's)
/// exact, a [`super::Diff`]'s as a document (its header lines exact, every other line prose).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Prose,
    Exact,
    Diff,
}

impl Route {
    /// The route below a newtype struct named `name`: exact below a [`Data`], a document below a [`super::Diff`]
    /// (unless exact already), else this one.
    fn below(self, name: &str) -> Route {
        match (self, name) {
            (Route::Exact, _) | (_, DATA) => Route::Exact,
            (_, super::diff::DIFF) => Route::Diff,
            (route, _) => route,
        }
    }
}

/// The serializer of [`for_model`]: `inner`'s, each string it is given written as its [`Route`] says.
struct Model<S> {
    inner: S,
    route: Route,
}

impl<S> Model<S> {
    /// `text` as this serializer writes a string: as it is when exact, as a document below a diff, else through the
    /// display door.
    fn text(&self, text: &str) -> String {
        match self.route {
            Route::Exact => text.to_string(),
            Route::Diff => super::diff::for_model(text),
            Route::Prose => super::printable_lines(text).into(),
        }
    }
}

/// A value serialized by [`Model`] below a member, on its route.
struct Routed<'a, T: ?Sized> {
    value: &'a T,
    route: Route,
}

impl<T: Serialize + ?Sized> Serialize for Routed<'_, T> {
    fn serialize<S: ser::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(Model {
            inner: serializer,
            route: self.route,
        })
    }
}

/// A sequence, a tuple or a struct being written through [`Model`].
struct Compound<C> {
    inner: C,
    route: Route,
}

impl<S: ser::Serializer> ser::Serializer for Model<S> {
    type Ok = S::Ok;
    type Error = S::Error;
    type SerializeSeq = Compound<S::SerializeSeq>;
    type SerializeTuple = Compound<S::SerializeTuple>;
    type SerializeTupleStruct = Compound<S::SerializeTupleStruct>;
    type SerializeTupleVariant = Compound<S::SerializeTupleVariant>;
    type SerializeMap = Keyed<S::SerializeMap>;
    type SerializeStruct = Compound<S::SerializeStruct>;
    type SerializeStructVariant = Compound<S::SerializeStructVariant>;

    fn serialize_bool(self, v: bool) -> Result<S::Ok, S::Error> {
        self.inner.serialize_bool(v)
    }
    fn serialize_i8(self, v: i8) -> Result<S::Ok, S::Error> {
        self.inner.serialize_i8(v)
    }
    fn serialize_i16(self, v: i16) -> Result<S::Ok, S::Error> {
        self.inner.serialize_i16(v)
    }
    fn serialize_i32(self, v: i32) -> Result<S::Ok, S::Error> {
        self.inner.serialize_i32(v)
    }
    fn serialize_i64(self, v: i64) -> Result<S::Ok, S::Error> {
        self.inner.serialize_i64(v)
    }
    fn serialize_i128(self, v: i128) -> Result<S::Ok, S::Error> {
        self.inner.serialize_i128(v)
    }
    fn serialize_u8(self, v: u8) -> Result<S::Ok, S::Error> {
        self.inner.serialize_u8(v)
    }
    fn serialize_u16(self, v: u16) -> Result<S::Ok, S::Error> {
        self.inner.serialize_u16(v)
    }
    fn serialize_u32(self, v: u32) -> Result<S::Ok, S::Error> {
        self.inner.serialize_u32(v)
    }
    fn serialize_u64(self, v: u64) -> Result<S::Ok, S::Error> {
        self.inner.serialize_u64(v)
    }
    fn serialize_u128(self, v: u128) -> Result<S::Ok, S::Error> {
        self.inner.serialize_u128(v)
    }
    fn serialize_f32(self, v: f32) -> Result<S::Ok, S::Error> {
        self.inner.serialize_f32(v)
    }
    fn serialize_f64(self, v: f64) -> Result<S::Ok, S::Error> {
        self.inner.serialize_f64(v)
    }
    fn serialize_char(self, v: char) -> Result<S::Ok, S::Error> {
        let text = self.text(v.encode_utf8(&mut [0; 4]));
        self.inner.serialize_str(&text)
    }
    fn serialize_str(self, v: &str) -> Result<S::Ok, S::Error> {
        let text = self.text(v);
        self.inner.serialize_str(&text)
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<S::Ok, S::Error> {
        self.inner.serialize_bytes(v)
    }
    fn serialize_none(self) -> Result<S::Ok, S::Error> {
        self.inner.serialize_none()
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<S::Ok, S::Error> {
        let route = self.route;
        self.inner.serialize_some(&Routed { value, route })
    }
    fn serialize_unit(self) -> Result<S::Ok, S::Error> {
        self.inner.serialize_unit()
    }
    fn serialize_unit_struct(self, name: &'static str) -> Result<S::Ok, S::Error> {
        self.inner.serialize_unit_struct(name)
    }
    /// A unit variant is a word of the code (`passed`, `error`): written as it is.
    fn serialize_unit_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
    ) -> Result<S::Ok, S::Error> {
        self.inner.serialize_unit_variant(name, index, variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<S::Ok, S::Error> {
        let route = self.route.below(name);
        self.inner
            .serialize_newtype_struct(name, &Routed { value, route })
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<S::Ok, S::Error> {
        let route = self.route;
        self.inner
            .serialize_newtype_variant(name, index, variant, &Routed { value, route })
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, S::Error> {
        Ok(Compound {
            inner: self.inner.serialize_seq(len)?,
            route: self.route,
        })
    }
    fn serialize_tuple(self, len: usize) -> Result<Self::SerializeTuple, S::Error> {
        Ok(Compound {
            inner: self.inner.serialize_tuple(len)?,
            route: self.route,
        })
    }
    fn serialize_tuple_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, S::Error> {
        Ok(Compound {
            inner: self.inner.serialize_tuple_struct(name, len)?,
            route: self.route,
        })
    }
    fn serialize_tuple_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleVariant, S::Error> {
        Ok(Compound {
            inner: self
                .inner
                .serialize_tuple_variant(name, index, variant, len)?,
            route: self.route,
        })
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Self::SerializeMap, S::Error> {
        Ok(Keyed {
            inner: self.inner.serialize_map(len)?,
            route: self.route,
            written: Default::default(),
        })
    }
    /// A raw value (serde_json writes one as a struct of this name) is text its maker wrote for its reader: kept.
    fn serialize_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStruct, S::Error> {
        Ok(Compound {
            inner: self.inner.serialize_struct(name, len)?,
            route: match name {
                RAW_VALUE => Route::Exact,
                _ => self.route,
            },
        })
    }
    fn serialize_struct_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStructVariant, S::Error> {
        Ok(Compound {
            inner: self
                .inner
                .serialize_struct_variant(name, index, variant, len)?,
            route: self.route,
        })
    }
    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

impl<C: ser::SerializeSeq> ser::SerializeSeq for Compound<C> {
    type Ok = C::Ok;
    type Error = C::Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), C::Error> {
        let route = self.route;
        self.inner.serialize_element(&Routed { value, route })
    }
    fn end(self) -> Result<C::Ok, C::Error> {
        self.inner.end()
    }
}

impl<C: ser::SerializeTuple> ser::SerializeTuple for Compound<C> {
    type Ok = C::Ok;
    type Error = C::Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), C::Error> {
        let route = self.route;
        self.inner.serialize_element(&Routed { value, route })
    }
    fn end(self) -> Result<C::Ok, C::Error> {
        self.inner.end()
    }
}

impl<C: ser::SerializeTupleStruct> ser::SerializeTupleStruct for Compound<C> {
    type Ok = C::Ok;
    type Error = C::Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), C::Error> {
        let route = self.route;
        self.inner.serialize_field(&Routed { value, route })
    }
    fn end(self) -> Result<C::Ok, C::Error> {
        self.inner.end()
    }
}

impl<C: ser::SerializeTupleVariant> ser::SerializeTupleVariant for Compound<C> {
    type Ok = C::Ok;
    type Error = C::Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), C::Error> {
        let route = self.route;
        self.inner.serialize_field(&Routed { value, route })
    }
    fn end(self) -> Result<C::Ok, C::Error> {
        self.inner.end()
    }
}

/// A map being written through [`Model`], with the keys it has written.
struct Keyed<C> {
    inner: C,
    route: Route,
    written: std::collections::HashSet<String>,
}

impl<C> Keyed<C> {
    /// `key` as no key written before it: two keys the display door writes the same (`‹masked›`) stay two members, the
    /// later one numbered (`‹masked› (2)`).
    fn distinct(&mut self, key: String) -> String {
        let mut named = key.clone();
        let mut n = 1;
        while !self.written.insert(named.clone()) {
            n += 1;
            named = format!("{key} ({n})");
        }
        named
    }
}

/// A map's keys are read as its values are (D-30(2), the owner's "Keys like values"): prose through the display door
/// unless marked [`Data`] (an id, a field's name a later call names: by its type, or by [`data_keys`]); its values
/// through [`Model`].
impl<C: ser::SerializeMap> ser::SerializeMap for Keyed<C> {
    type Ok = C::Ok;
    type Error = C::Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), C::Error> {
        let route = self.route;
        let shown = Routed { value: key, route }
            .serialize(serde_json::value::Serializer)
            .map_err(ser::Error::custom)?;
        match shown {
            Value::String(text) => {
                let named = self.distinct(text);
                self.inner.serialize_key(&named)
            }
            other => self.inner.serialize_key(&other),
        }
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), C::Error> {
        let route = self.route;
        self.inner.serialize_value(&Routed { value, route })
    }
    fn end(self) -> Result<C::Ok, C::Error> {
        self.inner.end()
    }
}

impl<C: ser::SerializeStruct> ser::SerializeStruct for Compound<C> {
    type Ok = C::Ok;
    type Error = C::Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), C::Error> {
        let route = self.route;
        self.inner.serialize_field(key, &Routed { value, route })
    }
    fn skip_field(&mut self, key: &'static str) -> Result<(), C::Error> {
        self.inner.skip_field(key)
    }
    fn end(self) -> Result<C::Ok, C::Error> {
        self.inner.end()
    }
}

impl<C: ser::SerializeStructVariant> ser::SerializeStructVariant for Compound<C> {
    type Ok = C::Ok;
    type Error = C::Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), C::Error> {
        let route = self.route;
        self.inner.serialize_field(key, &Routed { value, route })
    }
    fn skip_field(&mut self, key: &'static str) -> Result<(), C::Error> {
        self.inner.skip_field(key)
    }
    fn end(self) -> Result<C::Ok, C::Error> {
        self.inner.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";

    #[derive(serde::Serialize)]
    struct Reply {
        id: Data<String>,
        title: String,
        files: Vec<Data<String>>,
        fields: std::collections::BTreeMap<String, serde_json::Value>,
        span: crate::SourceSpan,
        path: crate::ProjectPath,
        note: Option<String>,
        edit: Option<Data<serde_json::Value>>,
    }

    fn reply() -> Reply {
        Reply {
            id: Data(KEY.to_string()),
            title: format!("Bar {KEY}"),
            files: vec![Data(format!("spec/{KEY}/a.spec"))],
            fields: [(
                KEY.to_string(),
                serde_json::json!([format!("name {KEY}"), 1]),
            )]
            .into(),
            span: crate::SourceSpan {
                file: crate::Sym::new(&format!("spec/{KEY}/a.spec")),
                start_line: 1,
                start_col: 1,
                end_line: 1,
                end_col: 2,
            },
            path: crate::ProjectPath::absolute(std::path::Path::new(&format!("/{KEY}"))),
            note: Some(format!("a\\t{KEY}\u{1b}")),
            edit: Some(Data(serde_json::json!({"new_text": KEY}))),
        }
    }

    /// The type routes: a model reads a [`Data`] member, a span and a path exact, every other string masked through
    /// the display door, each map's key as a value; a program reads the same reply as serde writes it, every key whole.
    #[test]
    fn a_model_reads_data_exact_and_prose_masked_by_type() {
        let model = for_model(&reply()).unwrap();
        assert_eq!(model["id"], KEY);
        assert_eq!(model["files"][0], format!("spec/{KEY}/a.spec"));
        assert_eq!(model["span"]["file"], format!("spec/{KEY}/a.spec"));
        assert!(model["path"].as_str().unwrap().contains(KEY), "{model}");
        assert_eq!(model["edit"]["new_text"], KEY);
        assert_eq!(model["title"], "Bar ‹masked›");
        // A key behind a written escape is masked, and an ESC is written as its escape (the display door).
        assert_eq!(model["note"], "a\\t‹masked›\\u{1b}");
        assert_eq!(
            model["fields"],
            serde_json::json!({"‹masked›": ["name ‹masked›", 1]})
        );
        let program = serde_json::to_value(reply()).unwrap();
        assert_eq!(program["title"], format!("Bar {KEY}"));
        assert_eq!(
            program["fields"][KEY],
            serde_json::json!([format!("name {KEY}"), 1])
        );
        assert_eq!(program["id"], KEY);
        assert_eq!(
            program["span"],
            serde_json::json!({"file": format!("spec/{KEY}/a.spec"), "start_line": 1, "start_col": 1, "end_line": 1, "end_col": 2})
        );
        // Every shape serde writes: unit and newtype variants, tuples, a char and a number.
        #[derive(serde::Serialize)]
        enum Shapes {
            Unit,
            Wrapped(String),
            Pair(String, Data<String>),
            Named { text: String, at: u32 },
        }
        let shapes = for_model(&(
            Shapes::Unit,
            Shapes::Wrapped(KEY.into()),
            Shapes::Pair(KEY.into(), Data(KEY.into())),
            Shapes::Named {
                text: KEY.into(),
                at: 3,
            },
            'x',
        ))
        .unwrap();
        assert_eq!(
            shapes,
            serde_json::json!(["Unit", {"Wrapped": "‹masked›"}, {"Pair": ["‹masked›", KEY]}, {"Named": {"text": "‹masked›", "at": 3}}, "x"])
        );
    }

    /// A map's key is read as a value is (D-30(2)): prose through the display door, at any depth, in the value and in
    /// the text a model reads; two keys the door writes the same stay two members; a program reads every key whole.
    #[test]
    fn a_model_reads_a_key_as_a_value_is() {
        let other = "ghp_Zq9kPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
        let value = serde_json::json!({
            KEY: 1,
            other: 2,
            format!("see {KEY}"): {"a\u{1b}": 3, "plain": [{KEY: 4}]},
        });
        let model = for_model(&value).unwrap();
        let keys = |value: &Value| -> std::collections::BTreeSet<String> {
            value.as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(
            keys(&model),
            ["‹masked›", "‹masked› (2)", "see ‹masked›"]
                .map(String::from)
                .into(),
            "{model}"
        );
        assert_eq!(
            model["see ‹masked›"],
            serde_json::json!({"a\\u{1b}": 3, "plain": [{"‹masked›": 4}]}),
            "{model}"
        );
        let text = Reader::Model.json(&value).unwrap();
        assert!(!text.contains("ghp_"), "{text}");
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), model);
        assert_eq!(serde_json::to_value(&value).unwrap(), value);
    }

    /// A key marked [`Data`], by its type or by [`data_keys`], is exact to a model; its value is read as its type says;
    /// a program reads the same map.
    #[test]
    fn a_model_reads_a_key_marked_data_exact() {
        #[derive(serde::Serialize)]
        struct Typed {
            ids: std::collections::BTreeMap<Data<String>, String>,
            #[serde(serialize_with = "data_keys")]
            fields: std::collections::BTreeMap<String, String>,
            #[serde(serialize_with = "data_keys")]
            counts: std::collections::BTreeMap<&'static str, u8>,
        }
        let typed = Typed {
            ids: [(Data(KEY.to_string()), format!("see {KEY}"))].into(),
            fields: [(KEY.to_string(), KEY.to_string())].into(),
            counts: [(KEY, 3)].into(),
        };
        let expected = |shown: &str| serde_json::json!({"ids": {KEY: format!("see {shown}")}, "fields": {KEY: shown}, "counts": {KEY: 3}});
        assert_eq!(for_model(&typed).unwrap(), expected("‹masked›"));
        assert_eq!(serde_json::to_value(&typed).unwrap(), expected(KEY));
    }

    /// A document made for a model as text keeps the order its type writes (as a program's text does), and a raw
    /// value spliced into it (a pack's export, made for the model already) as it is.
    #[test]
    fn a_model_s_text_keeps_the_type_s_order_and_a_raw_value_as_it_is() {
        #[derive(serde::Serialize)]
        struct Pack<'a> {
            route: Data<&'a str>,
            title: &'a str,
            graph: &'a serde_json::value::RawValue,
        }
        let raw = format!("{{\"id\":\"{KEY}\"}}");
        let graph = serde_json::value::RawValue::from_string(raw.clone()).unwrap();
        let pack = Pack {
            route: Data(KEY),
            title: KEY,
            graph: &graph,
        };
        assert_eq!(
            Reader::Model.json(&pack).unwrap(),
            format!("{{\"route\":\"{KEY}\",\"title\":\"‹masked›\",\"graph\":{raw}}}")
        );
        assert_eq!(
            Reader::Program.json(&pack).unwrap(),
            format!("{{\"route\":\"{KEY}\",\"title\":\"{KEY}\",\"graph\":{raw}}}")
        );
        assert_eq!(Reader::Model.prose(KEY), "‹masked›");
        assert_eq!(Reader::Program.prose(KEY), KEY);
    }
}
