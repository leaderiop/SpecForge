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
            Reader::Model => model_text(value, serde_json::ser::CompactFormatter),
        }
    }

    /// [`Reader::json`], indented as `serde_json::to_string_pretty` writes it: a document a person reads too (the
    /// data model, the extension outline).
    pub fn json_pretty<T: Serialize + ?Sized>(self, value: &T) -> serde_json::Result<String> {
        match self {
            Reader::Program => serde_json::to_string_pretty(value),
            Reader::Model => model_text(value, serde_json::ser::PrettyFormatter::new()),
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
    value.serialize(Model::of(
        value,
        serde_json::value::Serializer,
        Route::Prose,
    ))
}

/// [`for_model`] as JSON text, its members in the order the type writes them (a struct's fields as declared), as a
/// program's text is, laid out by `formatter`: what a document made for a model reads ([`Reader::json`],
/// [`Reader::json_pretty`]).
fn model_text<T: Serialize + ?Sized, F: serde_json::ser::Formatter>(
    value: &T,
    formatter: F,
) -> serde_json::Result<String> {
    let mut written = Vec::new();
    value.serialize(Model::of(
        value,
        &mut serde_json::Serializer::with_formatter(&mut written, formatter),
        Route::Prose,
    ))?;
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

/// The serializer of [`for_model`]: `inner`'s, each string it is given written as its [`Route`] says, and the keys of
/// the map it writes (when its value is one) by the names [`keys::names`] found for them first.
struct Model<S> {
    inner: S,
    route: Route,
    names: Option<Vec<Option<String>>>,
}

impl<S> Model<S> {
    /// The serializer of `value` on `route`: its map's key names found first, so a key the door changes is numbered
    /// past every key of the map, not only the keys written before it (D-32(4)).
    fn of<T: Serialize + ?Sized>(value: &T, inner: S, route: Route) -> Self {
        Model {
            inner,
            route,
            names: keys::names(value, route),
        }
    }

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
        self.value
            .serialize(Model::of(self.value, serializer, self.route))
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
            names: self.names.unwrap_or_default().into_iter(),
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

/// A map being written through [`Model`], with the names [`keys::names`] found for its keys, in its order.
struct Keyed<C> {
    inner: C,
    route: Route,
    names: std::vec::IntoIter<Option<String>>,
}

/// A map's keys are read as its values are (D-30(2), the owner's "Keys like values"): prose through the display door
/// unless marked [`Data`] (an id, a field's name a later call names: by its type, or by [`data_keys`]), each written by
/// the name found for it ([`keys::names`]: two keys the door writes the same stay two members, a key the door leaves
/// as it is never renamed); its values through [`Model`].
impl<C: ser::SerializeMap> ser::SerializeMap for Keyed<C> {
    type Ok = C::Ok;
    type Error = C::Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), C::Error> {
        if let Some(named) = self.names.next().flatten() {
            return self.inner.serialize_key(&named);
        }
        // A key that is no text (a number): as the door writes it.
        let route = self.route;
        let shown = Routed { value: key, route }
            .serialize(serde_json::value::Serializer)
            .map_err(ser::Error::custom)?;
        self.inner.serialize_key(&shown)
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

pub(super) mod keys;

#[cfg(test)]
mod tests;
