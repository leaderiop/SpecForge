//! The names a map's keys are written by for a model (D-32(4)): each key as the display door writes it, and, when two
//! keys are then alike, the one the door changed numbered `(n)` with the first `n` no key of the map holds. A key the
//! door leaves as it is (one its writer wrote, a `‹masked› (2)` included) keeps its own name, so it always names its
//! own member; the members keep their order. The map's keys are all read first ([`Scout`]) for this: a key written
//! later can hold the name an earlier one would take.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::ser::{self, Impossible, Serialize};
use serde_json::Value;

use super::{Route, Routed};

/// Each key of `value`'s map, in its order, by the name it is written as on `route`: `None` for a key that is no text.
/// `None` when `value` is no map.
pub(super) fn names<T: Serialize + ?Sized>(value: &T, route: Route) -> Option<Vec<Option<String>>> {
    Some(named(value.serialize(Scout { route }).ok()?))
}

/// The name of each of `keys`: a key the door left as it was written keeps it, and one the door changed takes what the
/// door wrote, or that and the first `(n)` no other key holds. Linear in the keys (D-33(6)): the search for keys written
/// alike goes on from the last number one of them took, and a number a key of the map holds is passed once.
pub(in crate::remedy) fn named(keys: Keys) -> Vec<Option<String>> {
    let mut taken: HashSet<String> = keys
        .iter()
        .flatten()
        .filter(|(written, shown)| written == shown)
        .map(|(_, shown)| shown.clone())
        .collect();
    let mut last: HashMap<String, usize> = HashMap::new();
    keys.into_iter()
        .map(|key| {
            let (written, shown) = key?;
            if written == shown {
                return Some(shown);
            }
            let n = last.entry(shown.clone()).or_insert(0);
            loop {
                *n += 1;
                let named = match *n {
                    1 => shown.clone(),
                    n => format!("{shown} ({n})"),
                };
                if taken.insert(named.clone()) {
                    return Some(named);
                }
            }
        })
        .collect()
}

/// Each key of a map: as its writer wrote it and as the door writes it on the map's route; `None` for one that is no
/// text.
pub(in crate::remedy) type Keys = Vec<Option<(String, String)>>;

/// A serializer that reads only a map's keys: any other value (and a map's values) it does not read.
struct Scout {
    route: Route,
}

/// What [`Scout`] answers for a value that is no map.
#[derive(Debug)]
struct NoMap;

impl fmt::Display for NoMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no map")
    }
}

impl std::error::Error for NoMap {}

impl ser::Error for NoMap {
    fn custom<M: fmt::Display>(_: M) -> Self {
        NoMap
    }
}

/// A map's keys, read by [`Scout`].
struct ScoutMap {
    route: Route,
    keys: Keys,
}

impl ser::SerializeMap for ScoutMap {
    type Ok = Keys;
    type Error = NoMap;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), NoMap> {
        let written = key.serialize(serde_json::value::Serializer);
        let shown = Routed {
            value: key,
            route: self.route,
        }
        .serialize(serde_json::value::Serializer);
        self.keys.push(match (written, shown) {
            (Ok(Value::String(written)), Ok(Value::String(shown))) => Some((written, shown)),
            _ => None,
        });
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, _: &T) -> Result<(), NoMap> {
        Ok(())
    }
    fn end(self) -> Result<Keys, NoMap> {
        Ok(self.keys)
    }
}

impl ser::Serializer for Scout {
    type Ok = Keys;
    type Error = NoMap;
    type SerializeSeq = Impossible<Keys, NoMap>;
    type SerializeTuple = Impossible<Keys, NoMap>;
    type SerializeTupleStruct = Impossible<Keys, NoMap>;
    type SerializeTupleVariant = Impossible<Keys, NoMap>;
    type SerializeMap = ScoutMap;
    type SerializeStruct = Impossible<Keys, NoMap>;
    type SerializeStructVariant = Impossible<Keys, NoMap>;

    fn serialize_map(self, _: Option<usize>) -> Result<ScoutMap, NoMap> {
        Ok(ScoutMap {
            route: self.route,
            keys: Vec::new(),
        })
    }
    fn serialize_bool(self, _: bool) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_i8(self, _: i8) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_i16(self, _: i16) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_i32(self, _: i32) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_i64(self, _: i64) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_u8(self, _: u8) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_u16(self, _: u16) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_u32(self, _: u32) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_u64(self, _: u64) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_f32(self, _: f32) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_f64(self, _: f64) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_char(self, _: char) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_str(self, _: &str) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_none(self) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    /// The value inside is its own serializer's to read: [`super::Model`] scouts it there.
    fn serialize_some<T: Serialize + ?Sized>(self, _: &T) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_unit(self) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Keys, NoMap> {
        Err(NoMap)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, NoMap> {
        Err(NoMap)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, NoMap> {
        Err(NoMap)
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, NoMap> {
        Err(NoMap)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, NoMap> {
        Err(NoMap)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct, NoMap> {
        Err(NoMap)
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, NoMap> {
        Err(NoMap)
    }
}
