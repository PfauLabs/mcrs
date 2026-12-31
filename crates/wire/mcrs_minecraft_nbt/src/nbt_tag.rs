use crate::big_endian::BigEndian;
use crate::check::pass;
use crate::error::MalformedString;
use crate::payload::{list_head, root_kind, take_array, take_string};
use crate::put::{
    Output, SinkOutput, check_length, check_level, positive_zero_f32, positive_zero_f64, put_array,
    put_string,
};
use mcrs_minecraft_wire::{Decode, Encode, Sink};
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::mem;
use std::vec::IntoIter;

use crate::{
    BYTE_ARRAY_ID, BYTE_ID, Budget, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    Kind, LIST_ID, LONG_ARRAY_ID, LONG_ID, Number, SHORT_ID, STRING_ID, StrRef, WriteError,
};

pub const NBT_ARRAY_TAG: &str = "__nbt_array";
pub const NBT_INT_ARRAY_TAG: &str = "__nbt_int_array";
pub const NBT_LONG_ARRAY_TAG: &str = "__nbt_long_array";
pub const NBT_BYTE_ARRAY_TAG: &str = "__nbt_byte_array";

#[derive(Clone, Debug)]
#[repr(u8)]
pub enum NbtTag {
    End = END_ID,
    Byte(i8) = BYTE_ID,
    Short(i16) = SHORT_ID,
    Int(i32) = INT_ID,
    Long(i64) = LONG_ID,
    Float(f32) = FLOAT_ID,
    Double(f64) = DOUBLE_ID,
    ByteArray(Box<[u8]>) = BYTE_ARRAY_ID,
    String(String) = STRING_ID,
    List(Vec<NbtTag>) = LIST_ID,
    Compound(NbtCompound) = COMPOUND_ID,
    IntArray(Vec<i32>) = INT_ARRAY_ID,
    LongArray(Vec<i64>) = LONG_ARRAY_ID,
}

#[must_use]
pub fn float_identity(value: f32) -> u32 {
    if value.is_nan() {
        f32::NAN.to_bits()
    } else {
        value.to_bits()
    }
}

#[must_use]
pub fn double_identity(value: f64) -> u64 {
    if value.is_nan() {
        f64::NAN.to_bits()
    } else {
        value.to_bits()
    }
}

impl PartialEq for NbtTag {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (NbtTag::End, NbtTag::End) => true,
            (NbtTag::Byte(left), NbtTag::Byte(right)) => left == right,
            (NbtTag::Short(left), NbtTag::Short(right)) => left == right,
            (NbtTag::Int(left), NbtTag::Int(right)) => left == right,
            (NbtTag::Long(left), NbtTag::Long(right)) => left == right,
            (NbtTag::Float(left), NbtTag::Float(right)) => {
                float_identity(*left) == float_identity(*right)
            }
            (NbtTag::Double(left), NbtTag::Double(right)) => {
                double_identity(*left) == double_identity(*right)
            }
            (NbtTag::ByteArray(left), NbtTag::ByteArray(right)) => left == right,
            (NbtTag::String(left), NbtTag::String(right)) => left == right,
            (NbtTag::List(left), NbtTag::List(right)) => left == right,
            (NbtTag::Compound(left), NbtTag::Compound(right)) => left == right,
            (NbtTag::IntArray(left), NbtTag::IntArray(right)) => left == right,
            (NbtTag::LongArray(left), NbtTag::LongArray(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for NbtTag {}

impl Hash for NbtTag {
    fn hash<H: Hasher>(&self, state: &mut H) {
        mem::discriminant(self).hash(state);
        match self {
            NbtTag::End => {}
            NbtTag::Byte(value) => value.hash(state),
            NbtTag::Short(value) => value.hash(state),
            NbtTag::Int(value) => value.hash(state),
            NbtTag::Long(value) => value.hash(state),
            NbtTag::Float(value) => float_identity(*value).hash(state),
            NbtTag::Double(value) => double_identity(*value).hash(state),
            NbtTag::ByteArray(value) => value.hash(state),
            NbtTag::String(value) => value.hash(state),
            NbtTag::List(value) => value.hash(state),
            NbtTag::Compound(value) => value.hash(state),
            NbtTag::IntArray(value) => value.hash(state),
            NbtTag::LongArray(value) => value.hash(state),
        }
    }
}

impl NbtTag {
    #[must_use]
    pub fn eq_unordered(&self, other: &NbtTag) -> bool {
        match (self, other) {
            (Self::Compound(left), Self::Compound(right)) => left.eq_unordered(right),
            (Self::List(left), Self::List(right)) => {
                left.len() == right.len()
                    && left
                        .iter()
                        .zip(right)
                        .all(|(left, right)| left.eq_unordered(right))
            }
            _ => self == other,
        }
    }

    fn heap_bytes(&self) -> usize {
        match self {
            Self::ByteArray(bytes) => bytes.len(),
            Self::String(text) => text.len(),
            Self::List(tags) => {
                mem::size_of_val(tags.as_slice()) + tags.iter().map(Self::heap_bytes).sum::<usize>()
            }
            Self::Compound(compound) => compound.heap_bytes(),
            Self::IntArray(values) => mem::size_of_val(values.as_slice()),
            Self::LongArray(values) => mem::size_of_val(values.as_slice()),
            Self::End
            | Self::Byte(_)
            | Self::Short(_)
            | Self::Int(_)
            | Self::Long(_)
            | Self::Float(_)
            | Self::Double(_) => 0,
        }
    }

    #[must_use]
    pub fn float(value: f32) -> Self {
        NbtTag::Float(if value == 0.0 { 0.0 } else { value })
    }

    #[must_use]
    pub fn double(value: f64) -> Self {
        NbtTag::Double(if value == 0.0 { 0.0 } else { value })
    }

    #[must_use]
    pub fn depth(&self, budget: u32) -> u32 {
        match self {
            NbtTag::Compound(compound) => compound.depth(budget),
            NbtTag::List(list) => Self::list_depth(list, budget),
            _ => 0,
        }
    }

    pub fn matches(&self, actual: &NbtTag) -> bool {
        match (self, actual) {
            (NbtTag::Compound(expected), NbtTag::Compound(actual)) => expected.matches(actual),
            (NbtTag::List(expected), NbtTag::List(actual)) if expected.is_empty() => {
                actual.is_empty()
            }
            (NbtTag::List(expected), NbtTag::List(actual)) => {
                actual.len() >= expected.len()
                    && expected
                        .iter()
                        .all(|element| actual.iter().any(|candidate| element.matches(candidate)))
            }
            (expected, actual) => expected == actual,
        }
    }

    pub fn write(&self, out: &mut Vec<u8>) -> Result<(), WriteError> {
        let start = out.len();
        let result = tree_tag(out, self);
        check_length(out, start, result)
    }

    pub const fn get_type_id(&self) -> u8 {
        // SAFETY: `NbtTag` is `repr(u8)`, so its first byte is the discriminant.
        unsafe { *(self as *const Self as *const u8) }
    }

    #[must_use]
    pub fn as_number(&self) -> Option<Number> {
        Some(match *self {
            Self::Byte(value) => Number::Byte(value),
            Self::Short(value) => Number::Short(value),
            Self::Int(value) => Number::Int(value),
            Self::Long(value) => Number::Long(value),
            Self::Float(value) => Number::Float(value),
            Self::Double(value) => Number::Double(value),
            _ => return None,
        })
    }

    pub fn extract_byte(&self) -> Option<i8> {
        match self {
            NbtTag::Byte(byte) => Some(*byte),
            _ => None,
        }
    }

    pub fn extract_short(&self) -> Option<i16> {
        match self {
            NbtTag::Short(short) => Some(*short),
            _ => None,
        }
    }

    pub fn extract_int(&self) -> Option<i32> {
        match self {
            NbtTag::Int(int) => Some(*int),
            _ => None,
        }
    }

    pub fn extract_long(&self) -> Option<i64> {
        match self {
            NbtTag::Long(long) => Some(*long),
            _ => None,
        }
    }

    pub fn extract_float(&self) -> Option<f32> {
        match self {
            NbtTag::Float(float) => Some(*float),
            _ => None,
        }
    }

    pub fn extract_double(&self) -> Option<f64> {
        match self {
            NbtTag::Double(double) => Some(*double),
            _ => None,
        }
    }

    pub fn extract_string(&self) -> Option<&str> {
        match self {
            NbtTag::String(string) => Some(string),
            _ => None,
        }
    }

    pub fn extract_list(&self) -> Option<&[NbtTag]> {
        match self {
            NbtTag::List(list) => Some(list),
            _ => None,
        }
    }

    pub fn extract_compound(&self) -> Option<&NbtCompound> {
        match self {
            NbtTag::Compound(compound) => Some(compound),
            _ => None,
        }
    }

    pub fn extract_int_array(&self) -> Option<&[i32]> {
        match self {
            NbtTag::IntArray(int_array) => Some(int_array),
            _ => None,
        }
    }
}

impl NbtTag {
    fn is_wrapped_list_element(element_type: u8, element: &NbtTag) -> bool {
        element_type == COMPOUND_ID
            && !matches!(element, NbtTag::Compound(compound) if !compound.is_wrapper())
    }

    fn list_element_id(list: &[NbtTag]) -> Option<u8> {
        let mut element_type = END_ID;
        for tag in list {
            let id = tag.get_type_id();
            if id == END_ID {
                return None;
            }
            if element_type == END_ID {
                element_type = id;
            } else if element_type != id {
                return Some(COMPOUND_ID);
            }
        }
        Some(element_type)
    }

    fn list_depth(list: &[NbtTag], budget: u32) -> u32 {
        let Some(budget) = budget.checked_sub(1) else {
            return 1;
        };
        let element_type = Self::list_element_id(list).unwrap_or(END_ID);
        deepest(list.iter().map(|element| {
            let levels = element.depth(budget);
            if Self::is_wrapped_list_element(element_type, element) {
                levels.saturating_add(1)
            } else {
                levels
            }
        }))
    }
}

pub fn deepest(levels: impl IntoIterator<Item = u32>) -> u32 {
    levels.into_iter().max().unwrap_or(0).saturating_add(1)
}

impl From<&str> for NbtTag {
    fn from(value: &str) -> Self {
        NbtTag::String(value.to_string())
    }
}

impl From<f32> for NbtTag {
    fn from(value: f32) -> Self {
        NbtTag::float(value)
    }
}

impl From<f64> for NbtTag {
    fn from(value: f64) -> Self {
        NbtTag::double(value)
    }
}

impl From<bool> for NbtTag {
    fn from(value: bool) -> Self {
        NbtTag::Byte(i8::from(value))
    }
}

impl Serialize for NbtTag {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let plain_lists = serializer.is_human_readable();
        match self {
            NbtTag::End => serializer.serialize_unit(),
            NbtTag::Byte(v) => serializer.serialize_i8(*v),
            NbtTag::Short(v) => serializer.serialize_i16(*v),
            NbtTag::Int(v) => serializer.serialize_i32(*v),
            NbtTag::Long(v) => serializer.serialize_i64(*v),
            NbtTag::Float(v) => serializer.serialize_f32(*v),
            NbtTag::Double(v) => serializer.serialize_f64(*v),
            NbtTag::ByteArray(v) if plain_lists => {
                serializer.collect_seq(v.iter().map(|b| *b as i8))
            }
            NbtTag::ByteArray(v) => {
                serializer.serialize_newtype_variant(NBT_ARRAY_TAG, 0, NBT_BYTE_ARRAY_TAG, v)
            }
            NbtTag::String(v) => serializer.serialize_str(v),
            NbtTag::List(v) => serializer.collect_seq(v),
            NbtTag::Compound(v) => v.serialize(serializer),
            NbtTag::IntArray(v) if plain_lists => serializer.collect_seq(v),
            NbtTag::IntArray(v) => {
                serializer.serialize_newtype_variant(NBT_ARRAY_TAG, 0, NBT_INT_ARRAY_TAG, v)
            }
            NbtTag::LongArray(v) if plain_lists => serializer.collect_seq(v),
            NbtTag::LongArray(v) => {
                serializer.serialize_newtype_variant(NBT_ARRAY_TAG, 0, NBT_LONG_ARRAY_TAG, v)
            }
        }
    }
}

impl<'de> Deserialize<'de> for NbtTag {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NbtTagVisitor;

        impl<'de> serde::de::Visitor<'de> for NbtTagVisitor {
            type Value = NbtTag;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("an NBT tag")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(NbtTag::Byte(i8::from(v)))
            }

            fn visit_i8<E>(self, v: i8) -> Result<Self::Value, E> {
                Ok(NbtTag::Byte(v))
            }

            fn visit_i16<E>(self, v: i16) -> Result<Self::Value, E> {
                Ok(NbtTag::Short(v))
            }

            fn visit_i32<E>(self, v: i32) -> Result<Self::Value, E> {
                Ok(NbtTag::Int(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(NbtTag::Long(v))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(i64::try_from(v).map_or_else(|_| NbtTag::double(v as f64), NbtTag::Long))
            }

            fn visit_f32<E>(self, v: f32) -> Result<Self::Value, E> {
                Ok(NbtTag::float(v))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(NbtTag::double(v))
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(NbtTag::String(v.to_string()))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut vec = Vec::new();
                while let Some(value) = seq.next_element()? {
                    vec.push(value);
                }
                Ok(NbtTag::List(vec))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                Ok(NbtTag::Compound(NbtCompound::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?))
            }

            fn visit_newtype_struct<D: serde::Deserializer<'de>>(
                self,
                deserializer: D,
            ) -> Result<Self::Value, D::Error> {
                deserializer.deserialize_any(self)
            }

            fn visit_enum<A: serde::de::EnumAccess<'de>>(
                self,
                data: A,
            ) -> Result<Self::Value, A::Error> {
                use serde::de::VariantAccess;
                let (variant, access): (String, _) = data.variant()?;
                match variant.as_str() {
                    NBT_BYTE_ARRAY_TAG => Ok(NbtTag::ByteArray(
                        access.newtype_variant::<Vec<u8>>()?.into_boxed_slice(),
                    )),
                    NBT_INT_ARRAY_TAG => Ok(NbtTag::IntArray(access.newtype_variant()?)),
                    NBT_LONG_ARRAY_TAG => Ok(NbtTag::LongArray(access.newtype_variant()?)),
                    other => Err(serde::de::Error::unknown_variant(
                        other,
                        &[NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG],
                    )),
                }
            }
        }

        deserializer.deserialize_newtype_struct(NBT_ARRAY_TAG, NbtTagVisitor)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NbtCompound {
    pub child_tags: Vec<(String, NbtTag)>,
}

impl NbtCompound {
    pub fn write_network(&self, out: &mut Vec<u8>) -> Result<(), WriteError> {
        write_compound(self, out, None)
    }

    pub fn write_file(&self, out: &mut Vec<u8>, name: &str) -> Result<(), WriteError> {
        write_compound(self, out, Some(name))
    }

    pub const fn new() -> NbtCompound {
        NbtCompound {
            child_tags: Vec::new(),
        }
    }

    #[must_use]
    pub fn eq_unordered(&self, other: &NbtCompound) -> bool {
        self.child_tags.len() == other.child_tags.len()
            && self
                .child_tags
                .iter()
                .all(|(key, value)| other.get(key).is_some_and(|held| value.eq_unordered(held)))
    }

    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        mem::size_of_val(self.child_tags.as_slice())
            + self
                .child_tags
                .iter()
                .map(|(name, tag)| name.len() + tag.heap_bytes())
                .sum::<usize>()
    }

    pub(crate) fn is_wrapper(&self) -> bool {
        !self.child_tags.is_empty() && self.child_tags.iter().all(|(key, _)| key.is_empty())
    }

    #[must_use]
    pub fn depth(&self, budget: u32) -> u32 {
        let Some(budget) = budget.checked_sub(1) else {
            return 1;
        };
        deepest(self.child_tags.iter().map(|(_, child)| child.depth(budget)))
    }

    pub fn matches(&self, actual: &NbtCompound) -> bool {
        self.child_tags.iter().all(|(key, expected)| {
            actual
                .get(key)
                .is_some_and(|actual| expected.matches(actual))
        })
    }

    pub fn merge(&mut self, source: &NbtCompound) {
        let mut pending: Vec<(&mut NbtCompound, &NbtCompound)> = vec![(self, source)];
        while let Some((target, source)) = pending.pop() {
            for (key, value) in &source.child_tags {
                let existing = target
                    .child_tags
                    .iter_mut()
                    .find(|(existing_key, _)| existing_key == key);
                let copy = match value {
                    NbtTag::Compound(_) => NbtTag::Compound(NbtCompound::new()),
                    _ => value.clone(),
                };
                match existing {
                    Some((_, NbtTag::Compound(_))) if matches!(value, NbtTag::Compound(_)) => {}
                    Some((_, existing)) => *existing = copy,
                    None => target.child_tags.push((key.clone(), copy)),
                }
            }
            for (key, value) in &mut target.child_tags {
                if let NbtTag::Compound(target_value) = value
                    && let Some(NbtTag::Compound(source_value)) = source.get(key)
                {
                    pending.push((target_value, source_value));
                }
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.child_tags.is_empty()
    }

    pub fn put(&mut self, name: &str, value: impl Into<NbtTag>) {
        let value = value.into();
        match self.child_tags.iter_mut().find(|(key, _)| key == name) {
            Some(entry) => entry.1 = value,
            None => self.child_tags.push((name.to_string(), value)),
        }
    }

    pub fn put_string(&mut self, name: &str, value: String) {
        self.put(name, NbtTag::String(value));
    }

    pub fn put_list(&mut self, name: &str, value: Vec<NbtTag>) {
        self.put(name, NbtTag::List(value));
    }

    pub fn put_byte(&mut self, name: &str, value: i8) {
        self.put(name, NbtTag::Byte(value));
    }

    pub fn put_bool(&mut self, name: &str, value: bool) {
        self.put(name, NbtTag::Byte(if value { 1 } else { 0 }));
    }

    pub fn put_false(&mut self, name: &str) {
        self.put(name, NbtTag::Byte(0));
    }

    pub fn put_short(&mut self, name: &str, value: i16) {
        self.put(name, NbtTag::Short(value));
    }

    pub fn put_int(&mut self, name: &str, value: i32) {
        self.put(name, NbtTag::Int(value));
    }
    pub fn put_long(&mut self, name: &str, value: i64) {
        self.put(name, NbtTag::Long(value));
    }

    pub fn put_float(&mut self, name: &str, value: f32) {
        self.put(name, NbtTag::float(value));
    }

    pub fn put_double(&mut self, name: &str, value: f64) {
        self.put(name, NbtTag::double(value));
    }

    pub fn put_component(&mut self, name: &str, value: NbtCompound) {
        self.put(name, NbtTag::Compound(value));
    }

    pub fn get_byte(&self, name: &str) -> Option<i8> {
        self.get(name).and_then(NbtTag::extract_byte)
    }

    #[inline]
    pub fn get(&self, name: &str) -> Option<&NbtTag> {
        self.child_tags
            .iter()
            .find(|k| k.0.as_str() == name)
            .map(|r| &r.1)
    }

    pub fn get_int(&self, name: &str) -> Option<i32> {
        self.get(name).and_then(NbtTag::extract_int)
    }

    pub fn get_long(&self, name: &str) -> Option<i64> {
        self.get(name).and_then(NbtTag::extract_long)
    }

    pub fn get_string(&self, name: &str) -> Option<&str> {
        self.get(name).and_then(|tag| tag.extract_string())
    }

    pub fn get_list(&self, name: &str) -> Option<&[NbtTag]> {
        self.get(name).and_then(|tag| tag.extract_list())
    }

    pub fn get_compound(&self, name: &str) -> Option<&NbtCompound> {
        self.get(name).and_then(|tag| tag.extract_compound())
    }

    pub fn get_int_array(&self, name: &str) -> Option<&[i32]> {
        self.get(name).and_then(|tag| tag.extract_int_array())
    }
}

impl FromIterator<(String, NbtTag)> for NbtCompound {
    fn from_iter<T: IntoIterator<Item = (String, NbtTag)>>(iter: T) -> Self {
        let mut compound = NbtCompound::new();
        for (key, value) in iter {
            compound.put(&key, value);
        }
        compound
    }
}

impl IntoIterator for NbtCompound {
    type Item = (String, NbtTag);
    type IntoIter = IntoIter<(String, NbtTag)>;

    fn into_iter(self) -> Self::IntoIter {
        self.child_tags.into_iter()
    }
}

impl Extend<(String, NbtTag)> for NbtCompound {
    fn extend<T: IntoIterator<Item = (String, NbtTag)>>(&mut self, iter: T) {
        self.child_tags.extend(iter);
    }
}

impl AsRef<NbtCompound> for NbtCompound {
    fn as_ref(&self) -> &NbtCompound {
        self
    }
}

impl Serialize for NbtCompound {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(self.child_tags.len()))?;
        for (key, value) in &self.child_tags {
            map.serialize_entry(key, &value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for NbtCompound {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CompoundVisitor;

        impl<'de> serde::de::Visitor<'de> for CompoundVisitor {
            type Value = NbtCompound;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("an NBT compound")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut child_tags = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    child_tags.push(entry);
                }
                Ok(NbtCompound {
                    child_tags: fold_duplicate_keys(child_tags),
                })
            }
        }

        deserializer.deserialize_map(CompoundVisitor)
    }
}

impl Encode for NbtCompound {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        out.put(&[COMPOUND_ID]);
        tree_compound(&mut SinkOutput(out), self, 1)?;
        Ok(())
    }
}

impl Encode for NbtTag {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        Ok(tree_tag(&mut SinkOutput(out), self)?)
    }
}

impl From<NbtCompound> for NbtTag {
    fn from(value: NbtCompound) -> Self {
        NbtTag::Compound(value)
    }
}

const LINEAR_SCAN_MAX: usize = 16;

fn has_duplicate_key<V>(entries: &[(String, V)]) -> bool {
    entries.iter().enumerate().any(|(index, (key, _))| {
        entries
            .iter()
            .skip(index + 1)
            .any(|(other, _)| other == key)
    })
}

#[must_use]
pub fn fold_duplicate_keys<V>(entries: Vec<(String, V)>) -> Vec<(String, V)> {
    if entries.len() < 2 {
        return entries;
    }
    if entries.len() <= LINEAR_SCAN_MAX && !has_duplicate_key(&entries) {
        return entries;
    }
    let mut by_key: Vec<(&str, usize)> = entries
        .iter()
        .enumerate()
        .map(|(index, (key, _))| (key.as_str(), index))
        .collect();
    by_key.sort_unstable();
    if by_key
        .windows(2)
        .all(|pair| matches!(pair, [first, second] if first.0 != second.0))
    {
        return entries;
    }
    let mut value_source: Vec<Option<usize>> = vec![None; entries.len()];
    for group in by_key.chunk_by(|first, second| first.0 == second.0) {
        if let (Some(first), Some(last)) = (group.first(), group.last())
            && let Some(source) = value_source.get_mut(first.1)
        {
            *source = Some(last.1);
        }
    }
    let mut slots: Vec<Option<(String, V)>> = entries.into_iter().map(Some).collect();
    let mut folded = Vec::with_capacity(slots.len());
    for (position, source) in value_source.into_iter().enumerate() {
        let Some(source) = source else {
            continue;
        };
        let Some((key, first_value)) = slots.get_mut(position).and_then(Option::take) else {
            continue;
        };
        let value = slots
            .get_mut(source)
            .and_then(Option::take)
            .map_or(first_value, |(_, last_value)| last_value);
        folded.push((key, value));
    }
    folded
}

fn write_compound(
    compound: &NbtCompound,
    out: &mut Vec<u8>,
    name: Option<&str>,
) -> Result<(), WriteError> {
    let start = out.len();
    out.push(COMPOUND_ID);
    let result = name
        .map_or(Ok(()), |name| put_string(out, name))
        .and_then(|()| tree_compound(out, compound, 1).map(drop));
    check_length(out, start, result)
}

fn tree_tag(out: &mut impl Output, tag: &NbtTag) -> Result<(), WriteError> {
    let kind = tag.get_type_id();
    out.put_bytes(&[kind]);
    if kind != END_ID {
        tree_payload(out, tag, 0)?;
    }
    Ok(())
}

#[inline(always)]
pub(crate) fn tree_payload(
    out: &mut impl Output,
    tag: &NbtTag,
    level: u32,
) -> Result<u32, WriteError> {
    match tag {
        NbtTag::List(list) => tree_list(out, list, level + 1),
        NbtTag::Compound(compound) => tree_compound(out, compound, level + 1),
        leaf => {
            tree_leaf(out, leaf)?;
            Ok(0)
        }
    }
}

#[inline(never)]
fn tree_leaf(out: &mut impl Output, tag: &NbtTag) -> Result<(), WriteError> {
    match tag {
        NbtTag::Byte(value) => out.put_bytes(&value.to_be_bytes()),
        NbtTag::Short(value) => out.put_bytes(&value.to_be_bytes()),
        NbtTag::Int(value) => out.put_bytes(&value.to_be_bytes()),
        NbtTag::Long(value) => out.put_bytes(&value.to_be_bytes()),
        NbtTag::Float(value) => out.put_bytes(&positive_zero_f32(*value).to_be_bytes()),
        NbtTag::Double(value) => out.put_bytes(&positive_zero_f64(*value).to_be_bytes()),
        NbtTag::ByteArray(values) => {
            out.reserve_bytes(4 + values.len());
            out.put_bytes(&(values.len() as u32).to_be_bytes());
            out.put_bytes(values);
        }
        NbtTag::String(value) => put_string(out, value)?,
        NbtTag::IntArray(values) => put_array(out, values, i32::to_be_bytes),
        NbtTag::LongArray(values) => put_array(out, values, i64::to_be_bytes),
        NbtTag::End | NbtTag::List(_) | NbtTag::Compound(_) => return Err(WriteError::EndTag),
    }
    Ok(())
}

fn tree_list(out: &mut impl Output, list: &[NbtTag], level: u32) -> Result<u32, WriteError> {
    check_level(level)?;
    let Some(kind) = NbtTag::list_element_id(list) else {
        return Err(WriteError::EndTag);
    };
    let [a, b, c, d] = (list.len() as u32).to_be_bytes();
    out.put_bytes(&[kind, a, b, c, d]);
    let mut levels = 0;
    for element in list {
        let child = if NbtTag::is_wrapped_list_element(kind, element) {
            check_level(level + 1)?;
            out.put_bytes(&[element.get_type_id(), 0, 0]);
            let child = tree_payload(out, element, level + 1)?;
            out.put_bytes(&[END_ID]);
            child + 1
        } else {
            tree_payload(out, element, level)?
        };
        levels = levels.max(child);
    }
    Ok(levels + 1)
}

fn tree_compound(
    out: &mut impl Output,
    compound: &NbtCompound,
    level: u32,
) -> Result<u32, WriteError> {
    check_level(level)?;
    let mut levels = 0;
    for (key, value) in &compound.child_tags {
        let kind = value.get_type_id();
        if kind == END_ID {
            return Err(WriteError::EndTag);
        }
        out.reserve_bytes(key.len() + 11);
        out.put_bytes(&[kind]);
        put_string(out, key)?;
        levels = levels.max(tree_payload(out, value, level)?);
    }
    out.put_bytes(&[END_ID]);
    Ok(levels + 1)
}

impl Decode<'_> for NbtCompound {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let mut rest = *r;
        let NbtTag::Compound(compound) = NbtTag::decode(&mut rest)? else {
            return Err(crate::Error::NoRootCompound(r.first().copied().unwrap_or(END_ID)).into());
        };
        *r = rest;
        Ok(compound)
    }
}

impl Decode<'_> for NbtTag {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        if let Some((&END_ID, rest)) = r.split_first() {
            *r = rest;
            return Ok(Self::End);
        }
        let mut payload = *r;
        let kind = root_kind(&mut payload)?;
        let budget = &mut Budget::unlimited();
        let rest = pass::<false>(payload, kind, 0, budget, &mut Vec::new(), |_| {})?;
        let tag = tree(&mut payload, kind)?;
        *r = rest;
        Ok(tag)
    }
}

#[inline]
fn number<const N: usize>(input: &mut &[u8]) -> [u8; N] {
    take_array(input).unwrap_or([0; N])
}

#[inline]
fn count(input: &mut &[u8]) -> usize {
    usize::try_from(i32::from_be_bytes(number(input))).unwrap_or_default()
}

fn text(input: &mut &[u8]) -> Result<String, MalformedString> {
    let bytes = take_string(input).unwrap_or_default();
    Ok(StrRef::new(bytes).to_str()?.into_owned())
}

pub(crate) fn tree(input: &mut &[u8], kind: Kind) -> Result<NbtTag, MalformedString> {
    match kind {
        Kind::List => list(input).map(NbtTag::List),
        Kind::Compound => compound(input).map(NbtTag::Compound),
        leaf_kind => leaf(input, leaf_kind),
    }
}

#[inline(never)]
fn leaf(input: &mut &[u8], kind: Kind) -> Result<NbtTag, MalformedString> {
    Ok(match kind {
        Kind::Byte => NbtTag::Byte(i8::from_be_bytes(number(input))),
        Kind::Short => NbtTag::Short(i16::from_be_bytes(number(input))),
        Kind::Int => NbtTag::Int(i32::from_be_bytes(number(input))),
        Kind::Long => NbtTag::Long(i64::from_be_bytes(number(input))),
        Kind::Float => NbtTag::float(f32::from_be_bytes(number(input))),
        Kind::Double => NbtTag::double(f64::from_be_bytes(number(input))),
        Kind::ByteArray => NbtTag::ByteArray(elements(input, 1).into()),
        Kind::String => NbtTag::String(text(input)?),
        Kind::IntArray => {
            NbtTag::IntArray(BigEndian::<4>::new(elements(input, 4)).iter().collect())
        }
        Kind::LongArray => {
            NbtTag::LongArray(BigEndian::<8>::new(elements(input, 8)).iter().collect())
        }
        Kind::List | Kind::Compound => return tree(input, kind),
    })
}

#[inline]
fn elements<'a>(input: &mut &'a [u8], size: usize) -> &'a [u8] {
    let length = count(input).saturating_mul(size).min(input.len());
    input.split_off(..length).unwrap_or_default()
}

fn list(input: &mut &[u8]) -> Result<Vec<NbtTag>, MalformedString> {
    let (element, length) = list_head(input).unwrap_or_default();
    let Some(kind) = Kind::from_id(element) else {
        return Ok(Vec::new());
    };
    let length = usize::try_from(length).unwrap_or_default().min(input.len());
    let mut elements = Vec::with_capacity(length);
    match kind {
        Kind::List => {
            for _ in 0..length {
                elements.push(NbtTag::List(list(input)?));
            }
        }
        Kind::Compound => {
            for _ in 0..length {
                elements.push(unwrapped(compound(input)?));
            }
        }
        leaf_kind => {
            for _ in 0..length {
                elements.push(leaf(input, leaf_kind)?);
            }
        }
    }
    Ok(elements)
}

fn unwrapped(mut compound: NbtCompound) -> NbtTag {
    if let [(key, _)] = compound.child_tags.as_slice()
        && key.is_empty()
        && let Some((_, value)) = compound.child_tags.pop()
    {
        return value;
    }
    NbtTag::Compound(compound)
}

fn compound(input: &mut &[u8]) -> Result<NbtCompound, MalformedString> {
    let mut entries = Vec::new();
    while let Some(kind) = take_array(input).and_then(|[id]| Kind::from_id(id)) {
        let key = text(input)?;
        entries.push((key, tree(input, kind)?));
    }
    let mut compound = NbtCompound::new();
    compound.child_tags = fold_duplicate_keys(entries);
    Ok(compound)
}
