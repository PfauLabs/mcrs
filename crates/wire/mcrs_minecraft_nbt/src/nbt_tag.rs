use crate::big_endian::{BigEndian, IntArray, LongArray};
use crate::check::pass;
use crate::error::{MAX_DEPTH, MalformedString};
use crate::payload::{list_head, root_kind, take_array, take_string};
use crate::put::{
    Output, SinkOutput, check_length, check_level, positive_zero_f32, positive_zero_f64, put_string,
};
use mcrs_minecraft_wire::{Decode, Encode, Sink};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::hash::{Hash, Hasher};
use std::mem;
use std::ops::{Deref, DerefMut};
use std::vec::IntoIter;

use crate::{
    BYTE_ARRAY_ID, BYTE_ID, Budget, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    Kind, LIST_ID, LONG_ARRAY_ID, LONG_ID, Number, SHORT_ID, STRING_ID, StrRef, TagString, TextRef,
    WriteError,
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
    String(TagString) = STRING_ID,
    List(List) = LIST_ID,
    Compound(NbtCompound) = COMPOUND_ID,
    IntArray(IntArray) = INT_ARRAY_ID,
    LongArray(LongArray) = LONG_ARRAY_ID,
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
        self.view() == other.view()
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
    pub fn eq_unordered<'a>(&self, other: impl Into<TagRef<'a>>) -> bool {
        match (self, other.into()) {
            (Self::Compound(left), TagRef::Compound(right)) => left.eq_unordered(right),
            (Self::List(left), TagRef::List(right)) => {
                left.len() == right.len()
                    && left
                        .items
                        .iter()
                        .zip(right.iter())
                        .all(|(left, right)| left.eq_unordered(right))
            }
            (left, right) => left.view() == right,
        }
    }

    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        match self {
            Self::ByteArray(bytes) => bytes.len(),
            Self::String(text) => text.len(),
            Self::List(tags) => {
                mem::size_of_val(tags.items.as_slice())
                    + tags.items.iter().map(Self::heap_bytes).sum::<usize>()
            }
            Self::Compound(compound) => compound.heap_bytes(),
            Self::IntArray(values) => mem::size_of_val(values.view().as_chunks()),
            Self::LongArray(values) => mem::size_of_val(values.view().as_chunks()),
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
            NbtTag::List(list) => Self::list_depth(&list.items, budget),
            _ => 0,
        }
    }

    pub fn matches(&self, actual: TagRef<'_>) -> bool {
        match (self, actual) {
            (NbtTag::Compound(expected), TagRef::Compound(actual)) => expected.matches(actual),
            (NbtTag::List(expected), TagRef::List(actual)) if expected.is_empty() => {
                actual.is_empty()
            }
            (NbtTag::List(expected), TagRef::List(actual)) => {
                actual.len() >= expected.len()
                    && expected
                        .items
                        .iter()
                        .all(|element| actual.iter().any(|candidate| element.matches(candidate)))
            }
            (expected, actual) => expected.view() == actual,
        }
    }

    pub fn write(&self, out: &mut Vec<u8>) -> Result<(), WriteError> {
        self.view().write(out)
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
            NbtTag::List(list) => Some(&list.items),
            _ => None,
        }
    }

    pub fn extract_compound(&self) -> Option<&NbtCompound> {
        match self {
            NbtTag::Compound(compound) => Some(compound),
            _ => None,
        }
    }

    #[must_use]
    pub fn kind(&self) -> Option<Kind> {
        Kind::from_id(self.get_type_id())
    }

    #[must_use]
    pub fn view(&self) -> TagRef<'_> {
        match self {
            Self::End => TagRef::End,
            Self::Byte(value) => TagRef::Byte(*value),
            Self::Short(value) => TagRef::Short(*value),
            Self::Int(value) => TagRef::Int(*value),
            Self::Long(value) => TagRef::Long(*value),
            Self::Float(value) => TagRef::Float(*value),
            Self::Double(value) => TagRef::Double(*value),
            Self::ByteArray(value) => TagRef::ByteArray(value),
            Self::String(value) => TagRef::String(value.into()),
            Self::List(value) => TagRef::List(value.view()),
            Self::Compound(value) => TagRef::Compound(value.view()),
            Self::IntArray(value) => TagRef::IntArray(value.view()),
            Self::LongArray(value) => TagRef::LongArray(value.view()),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_list(&self) -> Option<&List> {
        match self {
            Self::List(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_list_mut(&mut self) -> Option<&mut List> {
        match self {
            Self::List(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_compound(&self) -> Option<&NbtCompound> {
        match self {
            Self::Compound(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_compound_mut(&mut self) -> Option<&mut NbtCompound> {
        match self {
            Self::Compound(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn levels(&self) -> u32 {
        self.depth(MAX_DEPTH)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum TagRef<'t> {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(&'t [u8]),
    String(TextRef<'t>),
    List(ListRef<'t>),
    Compound(CompoundRef<'t>),
    IntArray(BigEndian<'t, 4>),
    LongArray(BigEndian<'t, 8>),
}

impl PartialEq for TagRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::End, Self::End) => true,
            (Self::Byte(left), Self::Byte(right)) => left == right,
            (Self::Short(left), Self::Short(right)) => left == right,
            (Self::Int(left), Self::Int(right)) => left == right,
            (Self::Long(left), Self::Long(right)) => left == right,
            (Self::Float(left), Self::Float(right)) => {
                float_identity(left) == float_identity(right)
            }
            (Self::Double(left), Self::Double(right)) => {
                double_identity(left) == double_identity(right)
            }
            (Self::ByteArray(left), Self::ByteArray(right)) => left == right,
            (Self::String(left), Self::String(right)) => left == right,
            (Self::List(left), Self::List(right)) => left == right,
            (Self::Compound(left), Self::Compound(right)) => left == right,
            (Self::IntArray(left), Self::IntArray(right)) => left == right,
            (Self::LongArray(left), Self::LongArray(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for TagRef<'_> {}

impl<'t> TagRef<'t> {
    #[must_use]
    pub fn kind(self) -> Option<Kind> {
        Some(match self {
            Self::End => return None,
            Self::Byte(_) => Kind::Byte,
            Self::Short(_) => Kind::Short,
            Self::Int(_) => Kind::Int,
            Self::Long(_) => Kind::Long,
            Self::Float(_) => Kind::Float,
            Self::Double(_) => Kind::Double,
            Self::ByteArray(_) => Kind::ByteArray,
            Self::String(_) => Kind::String,
            Self::List(_) => Kind::List,
            Self::Compound(_) => Kind::Compound,
            Self::IntArray(_) => Kind::IntArray,
            Self::LongArray(_) => Kind::LongArray,
        })
    }

    #[must_use]
    pub fn as_number(self) -> Option<Number> {
        Some(match self {
            Self::Byte(value) => Number::Byte(value),
            Self::Short(value) => Number::Short(value),
            Self::Int(value) => Number::Int(value),
            Self::Long(value) => Number::Long(value),
            Self::Float(value) => Number::Float(value),
            Self::Double(value) => Number::Double(value),
            _ => return None,
        })
    }

    #[must_use]
    pub fn as_str(self) -> Option<TextRef<'t>> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_list(self) -> Option<ListRef<'t>> {
        match self {
            Self::List(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_compound(self) -> Option<CompoundRef<'t>> {
        match self {
            Self::Compound(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn to_tag(self) -> NbtTag {
        match self {
            Self::End => NbtTag::End,
            Self::Byte(value) => NbtTag::Byte(value),
            Self::Short(value) => NbtTag::Short(value),
            Self::Int(value) => NbtTag::Int(value),
            Self::Long(value) => NbtTag::Long(value),
            Self::Float(value) => NbtTag::Float(value),
            Self::Double(value) => NbtTag::Double(value),
            Self::ByteArray(value) => NbtTag::ByteArray(value.into()),
            Self::String(value) => NbtTag::String(value.into()),
            Self::List(value) => NbtTag::List(value.to_list()),
            Self::Compound(value) => NbtTag::Compound(value.to_compound()),
            Self::IntArray(value) => NbtTag::IntArray(value.into()),
            Self::LongArray(value) => NbtTag::LongArray(value.into()),
        }
    }
}

impl TagRef<'_> {
    pub fn write(self, out: &mut Vec<u8>) -> Result<(), WriteError> {
        let start = out.len();
        let result = ref_tag(out, self);
        check_length(out, start, result)
    }
}

impl<'t> From<&'t NbtTag> for TagRef<'t> {
    fn from(tag: &'t NbtTag) -> Self {
        tag.view()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct List {
    items: Vec<NbtTag>,
}

impl List {
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[must_use]
    pub fn view(&self) -> ListRef<'_> {
        ListRef(self)
    }

    pub fn get(&self, index: usize) -> Option<&NbtTag> {
        self.items.get(index)
    }

    #[must_use]
    pub fn get_compound(&self, index: usize) -> Option<CompoundRef<'_>> {
        self.view().get_compound(index)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, NbtTag> {
        self.items.iter()
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut NbtTag> {
        self.items.get_mut(index)
    }

    pub fn items_mut(&mut self) -> &mut Vec<NbtTag> {
        &mut self.items
    }

    #[must_use]
    pub fn into_items(self) -> Vec<NbtTag> {
        self.items
    }

    #[must_use]
    pub fn nodes(&self) -> &[NbtTag] {
        &self.items
    }
}

impl From<Vec<NbtTag>> for List {
    fn from(items: Vec<NbtTag>) -> Self {
        Self { items }
    }
}

impl FromIterator<NbtTag> for List {
    fn from_iter<T: IntoIterator<Item = NbtTag>>(items: T) -> Self {
        Vec::from_iter(items).into()
    }
}

impl Deref for List {
    type Target = Vec<NbtTag>;

    fn deref(&self) -> &Self::Target {
        &self.items
    }
}

impl DerefMut for List {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.items
    }
}

impl IntoIterator for List {
    type Item = NbtTag;
    type IntoIter = IntoIter<NbtTag>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

impl<'t> IntoIterator for &'t List {
    type Item = &'t NbtTag;
    type IntoIter = std::slice::Iter<'t, NbtTag>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

impl<'t> IntoIterator for &'t mut List {
    type Item = &'t mut NbtTag;
    type IntoIter = std::slice::IterMut<'t, NbtTag>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter_mut()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListRef<'t>(&'t List);

impl<'t> ListRef<'t> {
    #[must_use]
    pub fn len(self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn get(self, index: usize) -> Option<TagRef<'t>> {
        self.0.items.get(index).map(NbtTag::view)
    }

    #[must_use]
    pub fn get_compound(self, index: usize) -> Option<CompoundRef<'t>> {
        self.get(index)?.as_compound()
    }

    pub fn iter(self) -> impl DoubleEndedIterator<Item = TagRef<'t>> + ExactSizeIterator {
        self.0.items.iter().map(NbtTag::view)
    }

    #[must_use]
    pub fn to_list(self) -> List {
        self.0.clone()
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
        NbtTag::String(value.into())
    }
}

macro_rules! tag_from {
    ($($source:ty => $variant:ident),* $(,)?) => {$(
        impl From<$source> for NbtTag {
            fn from(value: $source) -> Self {
                NbtTag::$variant(value.into())
            }
        }
    )*};
}

tag_from! {
    i8 => Byte,
    i16 => Short,
    i32 => Int,
    i64 => Long,
    String => String,
    &String => String,
    TagString => String,
    TextRef<'_> => String,
    Vec<NbtTag> => List,
    List => List,
    NbtCompound => Compound,
    Box<[u8]> => ByteArray,
    Vec<i32> => IntArray,
    IntArray => IntArray,
    Vec<i64> => LongArray,
    LongArray => LongArray,
}

impl From<Number> for NbtTag {
    fn from(value: Number) -> Self {
        match value {
            Number::Byte(value) => NbtTag::Byte(value),
            Number::Short(value) => NbtTag::Short(value),
            Number::Int(value) => NbtTag::Int(value),
            Number::Long(value) => NbtTag::Long(value),
            Number::Float(value) => NbtTag::float(value),
            Number::Double(value) => NbtTag::double(value),
        }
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
            NbtTag::List(v) => serializer.collect_seq(&v.items),
            NbtTag::Compound(v) => v.serialize(serializer),
            NbtTag::IntArray(v) if plain_lists => serializer.collect_seq(v.iter()),
            NbtTag::IntArray(v) => {
                serializer.serialize_newtype_variant(NBT_ARRAY_TAG, 0, NBT_INT_ARRAY_TAG, v)
            }
            NbtTag::LongArray(v) if plain_lists => serializer.collect_seq(v.iter()),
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
                Ok(NbtTag::from(v))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<Self::Value, A::Error> {
                let items = serde::de::value::SeqAccessDeserializer::new(seq);
                Ok(NbtTag::from(Vec::<NbtTag>::deserialize(items)?))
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
                    NBT_INT_ARRAY_TAG => Ok(NbtTag::from(access.newtype_variant::<Vec<i32>>()?)),
                    NBT_LONG_ARRAY_TAG => Ok(NbtTag::from(access.newtype_variant::<Vec<i64>>()?)),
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
    pub child_tags: Vec<(TagString, NbtTag)>,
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
    pub fn eq_unordered<'a>(&self, other: impl Into<CompoundRef<'a>>) -> bool {
        let other = other.into();
        self.child_tags.len() == other.len()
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

    pub fn matches(&self, actual: CompoundRef<'_>) -> bool {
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
                    && let Some(NbtTag::Compound(source_value)) = source.node(key)
                {
                    pending.push((target_value, source_value));
                }
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.child_tags.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.child_tags.len()
    }

    #[must_use]
    pub fn view(&self) -> CompoundRef<'_> {
        CompoundRef(self)
    }

    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.node(key).is_some()
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<TagRef<'_>> {
        self.view().get(key)
    }

    #[must_use]
    pub fn get_list(&self, key: &str) -> Option<ListRef<'_>> {
        self.view().get_list(key)
    }

    #[must_use]
    pub fn get_compound(&self, key: &str) -> Option<CompoundRef<'_>> {
        self.view().get_compound(key)
    }

    #[must_use]
    pub fn get_str(&self, key: &str) -> Option<Cow<'_, str>> {
        self.view().get_str(key)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (TextRef<'_>, TagRef<'_>)> {
        self.view().iter()
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut NbtTag> {
        self.child_tags
            .iter_mut()
            .find(|(name, _)| name == key)
            .map(|(_, tag)| tag)
    }

    pub fn iter_mut(&mut self) -> impl ExactSizeIterator<Item = (&str, &mut NbtTag)> {
        self.child_tags
            .iter_mut()
            .map(|(key, tag)| (key.as_str(), tag))
    }

    pub fn insert(
        &mut self,
        key: impl AsRef<str> + Into<TagString>,
        value: impl Into<NbtTag>,
    ) -> Option<NbtTag> {
        let value = value.into();
        if let Some(held) = self.get_mut(key.as_ref()) {
            return Some(mem::replace(held, value));
        }
        self.child_tags.push((key.into(), value));
        None
    }

    pub fn get_or_insert_with(&mut self, key: &str, make: impl FnOnce() -> NbtTag) -> &mut NbtTag {
        let entries = &mut self.child_tags;
        let (index, entry) = match entries.iter().position(|(name, _)| name == key) {
            Some(index) => (index, entries.remove(index)),
            None => (entries.len(), (key.into(), make())),
        };
        &mut entries.insert_mut(index, entry).1
    }

    pub fn remove(&mut self, key: &str) -> Option<NbtTag> {
        let index = self.child_tags.iter().position(|(name, _)| name == key)?;
        Some(self.child_tags.remove(index).1)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str, &mut NbtTag) -> bool) {
        self.child_tags.retain_mut(|(key, tag)| keep(key, tag));
    }

    pub fn rename_keys(&mut self, mut rename: impl FnMut(&str, &mut NbtTag) -> Option<TagString>) {
        let mut renamed = false;
        for (key, tag) in &mut self.child_tags {
            if let Some(name) = rename(key, tag) {
                *key = name;
                renamed = true;
            }
        }
        if renamed {
            self.child_tags = unite_repeated_keys(mem::take(&mut self.child_tags));
        }
    }

    pub fn clear(&mut self) {
        self.child_tags.clear();
    }

    pub fn shrink_to_fit(&mut self) {
        self.child_tags.shrink_to_fit();
    }

    #[must_use]
    pub fn levels(&self) -> u32 {
        self.depth(MAX_DEPTH)
    }

    pub fn get_byte(&self, name: &str) -> Option<i8> {
        self.node(name).and_then(NbtTag::extract_byte)
    }

    #[inline]
    pub fn node(&self, name: &str) -> Option<&NbtTag> {
        self.child_tags
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, tag)| tag)
    }

    pub fn get_int(&self, name: &str) -> Option<i32> {
        self.node(name).and_then(NbtTag::extract_int)
    }

    pub fn get_long(&self, name: &str) -> Option<i64> {
        self.node(name).and_then(NbtTag::extract_long)
    }

    pub fn get_string(&self, name: &str) -> Option<&str> {
        self.node(name).and_then(|tag| tag.extract_string())
    }

    pub fn node_list(&self, name: &str) -> Option<&[NbtTag]> {
        self.node(name).and_then(|tag| tag.extract_list())
    }

    pub fn node_compound(&self, name: &str) -> Option<&NbtCompound> {
        self.node(name).and_then(|tag| tag.extract_compound())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompoundRef<'t>(&'t NbtCompound);

impl<'t> CompoundRef<'t> {
    #[must_use]
    pub fn len(self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn contains_key(self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    #[must_use]
    pub fn get(self, key: &str) -> Option<TagRef<'t>> {
        self.0.node(key).map(NbtTag::view)
    }

    #[must_use]
    pub fn get_list(self, key: &str) -> Option<ListRef<'t>> {
        self.get(key)?.as_list()
    }

    #[must_use]
    pub fn get_compound(self, key: &str) -> Option<CompoundRef<'t>> {
        self.get(key)?.as_compound()
    }

    #[must_use]
    pub fn get_str(self, key: &str) -> Option<Cow<'t, str>> {
        self.get(key)?.as_str().map(TextRef::as_str)
    }

    #[must_use]
    pub fn levels(self) -> u32 {
        self.0.levels()
    }

    pub fn iter(self) -> impl ExactSizeIterator<Item = (TextRef<'t>, TagRef<'t>)> {
        self.0
            .child_tags
            .iter()
            .map(|(key, tag)| (key.into(), tag.view()))
    }

    #[must_use]
    pub fn to_compound(self) -> NbtCompound {
        self.0.clone()
    }

    #[must_use]
    pub fn node(self) -> &'t NbtCompound {
        self.0
    }
}

impl<'t> From<&'t NbtCompound> for CompoundRef<'t> {
    fn from(compound: &'t NbtCompound) -> Self {
        compound.view()
    }
}

impl<K: Into<TagString>> FromIterator<(K, NbtTag)> for NbtCompound {
    fn from_iter<T: IntoIterator<Item = (K, NbtTag)>>(entries: T) -> Self {
        let entries = entries.into_iter().map(|(key, tag)| (key.into(), tag));
        NbtCompound {
            child_tags: unite_repeated_keys(entries.collect()),
        }
    }
}

impl IntoIterator for NbtCompound {
    type Item = (TagString, NbtTag);
    type IntoIter = IntoIter<(TagString, NbtTag)>;

    fn into_iter(self) -> Self::IntoIter {
        self.child_tags.into_iter()
    }
}

impl<K: Into<TagString>> Extend<(K, NbtTag)> for NbtCompound {
    fn extend<T: IntoIterator<Item = (K, NbtTag)>>(&mut self, entries: T) {
        self.child_tags
            .extend(entries.into_iter().map(|(key, tag)| (key.into(), tag)));
        self.child_tags = unite_repeated_keys(mem::take(&mut self.child_tags));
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
            map.serialize_entry(key.as_str(), value)?;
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
                while let Some((key, tag)) = map.next_entry::<String, _>()? {
                    child_tags.push((key.into(), tag));
                }
                Ok(NbtCompound {
                    child_tags: unite_repeated_keys(child_tags),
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

const LINEAR_SCAN_MAX: usize = 16;

fn has_duplicate_key<K: PartialEq, V>(entries: &[(K, V)]) -> bool {
    entries.iter().enumerate().any(|(index, (key, _))| {
        entries
            .iter()
            .skip(index + 1)
            .any(|(other, _)| other == key)
    })
}

#[must_use]
pub fn unite_repeated_keys<K: Ord, V>(entries: Vec<(K, V)>) -> Vec<(K, V)> {
    if entries.len() < 2 {
        return entries;
    }
    if entries.len() <= LINEAR_SCAN_MAX && !has_duplicate_key(&entries) {
        return entries;
    }
    let mut by_key: Vec<(&K, usize)> = entries
        .iter()
        .enumerate()
        .map(|(index, (key, _))| (key, index))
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
    let mut slots: Vec<Option<(K, V)>> = entries.into_iter().map(Some).collect();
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

fn ref_tag(out: &mut impl Output, tag: TagRef<'_>) -> Result<(), WriteError> {
    out.put_bytes(&[tag.kind().map_or(END_ID, Kind::id)]);
    match tag {
        TagRef::End => {}
        TagRef::List(list) => drop(tree_list(out, &list.0.items, 1)?),
        TagRef::Compound(compound) => drop(tree_compound(out, compound.0, 1)?),
        leaf => tree_leaf(out, leaf)?,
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
            tree_leaf(out, leaf.view())?;
            Ok(0)
        }
    }
}

#[inline(never)]
fn tree_leaf(out: &mut impl Output, tag: TagRef<'_>) -> Result<(), WriteError> {
    match tag {
        TagRef::Byte(value) => out.put_bytes(&value.to_be_bytes()),
        TagRef::Short(value) => out.put_bytes(&value.to_be_bytes()),
        TagRef::Int(value) => out.put_bytes(&value.to_be_bytes()),
        TagRef::Long(value) => out.put_bytes(&value.to_be_bytes()),
        TagRef::Float(value) => out.put_bytes(&positive_zero_f32(value).to_be_bytes()),
        TagRef::Double(value) => out.put_bytes(&positive_zero_f64(value).to_be_bytes()),
        TagRef::ByteArray(values) => {
            out.reserve_bytes(4 + values.len());
            out.put_bytes(&(values.len() as u32).to_be_bytes());
            out.put_bytes(values);
        }
        TagRef::String(value) => put_string(out, &value.as_str())?,
        TagRef::IntArray(values) => put_elements(out, values),
        TagRef::LongArray(values) => put_elements(out, values),
        TagRef::End | TagRef::List(_) | TagRef::Compound(_) => return Err(WriteError::EndTag),
    }
    Ok(())
}

fn put_elements<const N: usize>(out: &mut impl Output, values: BigEndian<'_, N>) {
    let bytes = values.as_chunks().as_flattened();
    out.reserve_bytes(4 + bytes.len());
    out.put_bytes(&(values.len() as u32).to_be_bytes());
    out.put_bytes(bytes);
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
        Kind::List => list(input).map(NbtTag::from),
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
        Kind::String => NbtTag::from(text(input)?),
        Kind::IntArray => NbtTag::IntArray(BigEndian::new(elements(input, 4)).into()),
        Kind::LongArray => NbtTag::LongArray(BigEndian::new(elements(input, 8)).into()),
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
                elements.push(NbtTag::from(list(input)?));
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
        entries.push((key.into(), tree(input, kind)?));
    }
    let mut compound = NbtCompound::new();
    compound.child_tags = unite_repeated_keys(entries);
    Ok(compound)
}
