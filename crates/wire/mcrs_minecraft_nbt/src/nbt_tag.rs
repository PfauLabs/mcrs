use crate::nbt_read_helper::{NbtReadHelper, READ_STEP, cautious_capacity, get_nbt_string};
use crate::wire::SinkWriter;
use crate::write_adaptor::WriteAdaptor;
use mcrs_minecraft_wire::{Decode, Encode, Sink};
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::io::{Cursor, Read, Seek, Write};
use std::mem;
use std::vec::IntoIter;

use crate::budget;
use crate::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, Error, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID,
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

    pub const fn get_type_id(&self) -> u8 {
        // SAFETY: `NbtTag` is `repr(u8)`, so its first byte is the discriminant.
        unsafe { *(self as *const Self as *const u8) }
    }

    pub fn serialize<W: Write>(&self, w: &mut WriteAdaptor<W>) -> Result<(), Error> {
        w.write_u8(self.get_type_id())?;
        self.serialize_data(w)?;
        Ok(())
    }

    pub fn serialize_data<W: Write>(&self, w: &mut WriteAdaptor<W>) -> Result<(), Error> {
        match self {
            NbtTag::List(list) => Self::serialize_list(list, w),
            NbtTag::Compound(compound) => compound.serialize_content(w),
            _ => self.serialize_flat_data(w),
        }
    }

    #[inline(never)]
    fn serialize_flat_data<W: Write>(&self, w: &mut WriteAdaptor<W>) -> Result<(), Error> {
        match self {
            NbtTag::End => {}
            NbtTag::Byte(byte) => w.write_i8(*byte)?,
            NbtTag::Short(short) => w.write_i16(*short)?,
            NbtTag::Int(int) => w.write_i32(*int)?,
            NbtTag::Long(long) => w.write_i64(*long)?,
            NbtTag::Float(float) => w.write_f32(*float)?,
            NbtTag::Double(double) => w.write_f64(*double)?,
            NbtTag::ByteArray(byte_array) => {
                let len = byte_array.len();
                w.write_collection_length(len)?;
                w.write_slice(byte_array)?;
            }
            NbtTag::String(string) => {
                w.write_string(string)?;
            }
            NbtTag::List(_) | NbtTag::Compound(_) => self.serialize_data(w)?,
            NbtTag::IntArray(int_array) => {
                let len = int_array.len();
                w.write_collection_length(len)?;
                for int in int_array {
                    w.write_i32(*int)?;
                }
            }
            NbtTag::LongArray(long_array) => {
                let len = long_array.len();
                w.write_collection_length(len)?;
                for long in long_array {
                    w.write_i64(*long)?;
                }
            }
        };
        Ok(())
    }

    pub fn deserialize<R: Read + Seek>(reader: &mut NbtReadHelper<R>) -> Result<NbtTag, Error> {
        let tag_id = reader.read_root_kind()?;
        Self::deserialize_data(reader, tag_id)
    }

    pub fn skip_data<R: Read + Seek>(
        reader: &mut NbtReadHelper<R>,
        tag_id: u8,
    ) -> Result<(), Error> {
        Self::walk_data(reader, tag_id, &mut skip_run)
    }

    pub(crate) fn walk_data<R: Read + Seek, F>(
        reader: &mut NbtReadHelper<R>,
        tag_id: u8,
        run: &mut F,
    ) -> Result<(), Error>
    where
        F: FnMut(&mut NbtReadHelper<R>, Step) -> Result<(), Error>,
    {
        if let Some(size) = fixed_size(tag_id) {
            return run(
                reader,
                Step::Run(FixedRun {
                    kind: tag_id,
                    size,
                    count: 1,
                }),
            );
        }
        match tag_id {
            END_ID => Ok(()),
            BYTE_ARRAY_ID => {
                let len = reader.read_array_length(BYTE_ID)?;
                reader.skip_bytes(len as i64)
            }
            STRING_ID => {
                let len = reader.read_string_length()?;
                run(reader, Step::String(len))
            }
            LIST_ID => {
                let ListHeader {
                    element: tag_type_id,
                    len,
                } = read_list_header(reader)?;
                reader.push_depth()?;
                if let Some(size) = fixed_size(tag_type_id) {
                    run(
                        reader,
                        Step::Run(FixedRun {
                            kind: tag_type_id,
                            size,
                            count: len,
                        }),
                    )?;
                } else {
                    for _ in 0..len {
                        Self::walk_data(reader, tag_type_id, run)?;
                    }
                }
                reader.pop_depth();
                Ok(())
            }
            COMPOUND_ID => {
                reader.push_depth()?;
                NbtCompound::walk_content(reader, run)?;
                reader.pop_depth();
                Ok(())
            }
            INT_ARRAY_ID => {
                let len = reader.read_array_length(INT_ID)?;
                run(
                    reader,
                    Step::Run(FixedRun {
                        kind: INT_ID,
                        size: 4,
                        count: len,
                    }),
                )
            }
            LONG_ARRAY_ID => {
                let len = reader.read_array_length(LONG_ID)?;
                run(
                    reader,
                    Step::Run(FixedRun {
                        kind: LONG_ID,
                        size: 8,
                        count: len,
                    }),
                )
            }
            _ => Err(Error::UnknownTagId(tag_id)),
        }
    }

    pub fn deserialize_data<R: Read + Seek>(
        reader: &mut NbtReadHelper<R>,
        tag_id: u8,
    ) -> Result<NbtTag, Error> {
        match tag_id {
            LIST_ID => Self::deserialize_list(reader).map(NbtTag::List),
            COMPOUND_ID => Self::deserialize_compound(reader).map(NbtTag::Compound),
            _ => Self::deserialize_flat_data(reader, tag_id),
        }
    }

    #[inline(never)]
    fn deserialize_flat_data<R: Read + Seek>(
        reader: &mut NbtReadHelper<R>,
        tag_id: u8,
    ) -> Result<NbtTag, Error> {
        match tag_id {
            END_ID => Ok(NbtTag::End),
            BYTE_ID => {
                let byte = reader.get_i8()?;
                Ok(NbtTag::Byte(byte))
            }
            SHORT_ID => {
                let short = reader.get_i16()?;
                Ok(NbtTag::Short(short))
            }
            INT_ID => {
                let int = reader.get_i32()?;
                Ok(NbtTag::Int(int))
            }
            LONG_ID => {
                let long = reader.get_i64()?;
                Ok(NbtTag::Long(long))
            }
            FLOAT_ID => {
                let float = reader.get_f32()?;
                Ok(NbtTag::float(float))
            }
            DOUBLE_ID => {
                let double = reader.get_f64()?;
                Ok(NbtTag::double(double))
            }
            BYTE_ARRAY_ID => {
                let len = reader.read_array_length(BYTE_ID)?;
                let byte_array = reader.read_boxed_slice(len)?;
                Ok(NbtTag::ByteArray(byte_array))
            }
            STRING_ID => Ok(NbtTag::String(get_nbt_string(reader)?)),
            LIST_ID | COMPOUND_ID => Self::deserialize_data(reader, tag_id),
            INT_ARRAY_ID => {
                let len = reader.read_array_length(INT_ID)?;
                let mut int_array = Vec::with_capacity(cautious_capacity::<i32>(len, READ_STEP));
                for _ in 0..len {
                    let int = reader.get_i32()?;
                    int_array.push(int);
                }
                Ok(NbtTag::IntArray(int_array))
            }
            LONG_ARRAY_ID => {
                let len = reader.read_array_length(LONG_ID)?;
                let mut long_array = Vec::with_capacity(cautious_capacity::<i64>(len, READ_STEP));
                for _ in 0..len {
                    let long = reader.get_i64()?;
                    long_array.push(long);
                }
                Ok(NbtTag::LongArray(long_array))
            }
            _ => Err(Error::UnknownTagId(tag_id)),
        }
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

    fn deserialize_list<R: Read + Seek>(
        reader: &mut NbtReadHelper<R>,
    ) -> Result<Vec<NbtTag>, Error> {
        let ListHeader {
            element: tag_type_id,
            len,
        } = read_list_header(reader)?;
        reader.push_depth()?;
        let mut list = Vec::with_capacity(cautious_capacity::<NbtTag>(len, READ_STEP));
        for _ in 0..len {
            NbtTag::deserialize_data(reader, tag_type_id)
                .map(|tag| list.push(Self::unwrap_element(tag)))?;
        }
        reader.pop_depth();
        Ok(list)
    }

    #[inline(never)]
    fn unwrap_element(tag: NbtTag) -> NbtTag {
        match tag {
            NbtTag::Compound(mut compound) if compound.is_wrapper() => {
                match compound.child_tags.pop() {
                    Some((_, tag)) => tag,
                    None => NbtTag::Compound(compound),
                }
            }
            tag => tag,
        }
    }

    fn deserialize_compound<R: Read + Seek>(
        reader: &mut NbtReadHelper<R>,
    ) -> Result<NbtCompound, Error> {
        reader.push_depth()?;
        let compound = NbtCompound::deserialize_content(reader)?;
        reader.pop_depth();
        Ok(compound)
    }

    fn list_element_type(list: &[NbtTag]) -> Result<u8, Error> {
        Self::list_element_id(list)
            .ok_or_else(|| Error::SerdeError("a list cannot hold TAG_End".to_string()))
    }

    fn serialize_list<W: Write>(list: &[NbtTag], w: &mut WriteAdaptor<W>) -> Result<(), Error> {
        let element_type = Self::list_element_type(list)?;
        w.write_u8(element_type)?;
        w.write_collection_length(list.len())?;
        for nbt_tag in list {
            if Self::is_wrapped_list_element(element_type, nbt_tag) {
                Self::write_wrapper_header(nbt_tag, w)?;
                nbt_tag.serialize_data(w)?;
                w.write_u8(END_ID)?;
            } else {
                nbt_tag.serialize_data(w)?;
            }
        }
        Ok(())
    }

    #[inline(never)]
    fn write_wrapper_header<W: Write>(
        nbt_tag: &NbtTag,
        w: &mut WriteAdaptor<W>,
    ) -> Result<(), Error> {
        w.write_u8(nbt_tag.get_type_id())?;
        w.write_string("")
    }
}

#[derive(Clone, Copy)]
pub(crate) struct FixedRun {
    pub(crate) kind: u8,
    pub(crate) size: i64,
    pub(crate) count: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum Step {
    Run(FixedRun),
    Key(usize),
    String(usize),
}

pub(crate) fn skip_run<R: Read + Seek>(
    reader: &mut NbtReadHelper<R>,
    step: Step,
) -> Result<(), Error> {
    match step {
        Step::Run(run) => reader.skip_bytes(run.count as i64 * run.size),
        Step::Key(len) | Step::String(len) => reader.skip_bytes(len as i64),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListHeader {
    pub element: u8,
    pub len: usize,
}

pub fn read_list_header<R: Read + Seek>(
    reader: &mut NbtReadHelper<R>,
) -> Result<ListHeader, Error> {
    let element_type = reader.get_u8()?;
    let len = reader.read_list_length()?;
    let count = len as u64;
    let element = 4 + budget::value_charge(element_type);
    budget::charge(element.saturating_mul(count).saturating_add(5), count)?;
    if element_type == END_ID && len > 0 {
        return Err(Error::SerdeError("a list cannot hold TAG_End".to_string()));
    }
    Ok(ListHeader {
        element: element_type,
        len,
    })
}

pub fn wrapper_payload<R: Read + Seek>(input: &mut NbtReadHelper<R>) -> Result<Option<u8>, Error> {
    let start = input.position()?;
    let spent_at_start = budget::spent();
    let tag = input.read_entry_kind()?;
    if tag != END_ID && input.read_string_length()? == 0 {
        let payload = input.position()?;
        let spent_at_payload = budget::spent();
        NbtTag::skip_data(input, tag)?;
        if input.read_entry_kind()? == END_ID {
            input.seek_to(payload)?;
            budget::rewind(spent_at_payload);
            return Ok(Some(tag));
        }
    }
    input.seek_to(start)?;
    budget::rewind(spent_at_start);
    Ok(None)
}

#[must_use]
fn fixed_size(tag_id: u8) -> Option<i64> {
    match tag_id {
        BYTE_ID => Some(1),
        SHORT_ID => Some(2),
        INT_ID | FLOAT_ID => Some(4),
        LONG_ID | DOUBLE_ID => Some(8),
        _ => None,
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
    #[expect(
        clippy::too_many_lines,
        reason = "the visitor type and its impls are local to the deserializer they serve"
    )]
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NbtTagVisitor {
            json_numbers: bool,
        }

        impl NbtTagVisitor {
            fn integer(&self, v: i64) -> NbtTag {
                if !self.json_numbers {
                    return NbtTag::Long(v);
                }
                if let Ok(v) = i8::try_from(v) {
                    NbtTag::Byte(v)
                } else if let Ok(v) = i16::try_from(v) {
                    NbtTag::Short(v)
                } else if let Ok(v) = i32::try_from(v) {
                    NbtTag::Int(v)
                } else {
                    NbtTag::Long(v)
                }
            }

            fn float(&self, v: f64) -> NbtTag {
                if !self.json_numbers {
                    return NbtTag::double(v);
                }
                if v.fract() == 0.0 && (-9223372036854775808.0..9223372036854775808.0).contains(&v)
                {
                    self.integer(v as i64)
                } else if f64::from(v as f32) == v {
                    NbtTag::float(v as f32)
                } else {
                    NbtTag::double(v)
                }
            }
        }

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
                Ok(self.integer(v))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                match i64::try_from(v) {
                    Ok(v) => Ok(self.integer(v)),
                    Err(_) if self.json_numbers => Ok(self.float(v as f64)),
                    Err(err) => Err(E::custom(err)),
                }
            }

            fn visit_f32<E>(self, v: f32) -> Result<Self::Value, E> {
                Ok(NbtTag::float(v))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(self.float(v))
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

        let visitor = NbtTagVisitor {
            json_numbers: deserializer.is_human_readable() && !crate::reading_binary(),
        };
        deserializer.deserialize_newtype_struct(NBT_ARRAY_TAG, visitor)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NbtCompound {
    pub child_tags: Vec<(String, NbtTag)>,
}

impl NbtCompound {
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

    fn is_wrapper(&self) -> bool {
        matches!(self.child_tags.as_slice(), [(key, _)] if key.is_empty())
    }

    fn walk_content<R: Read + Seek, F>(
        reader: &mut NbtReadHelper<R>,
        run: &mut F,
    ) -> Result<(), Error>
    where
        F: FnMut(&mut NbtReadHelper<R>, Step) -> Result<(), Error>,
    {
        loop {
            let tag_id = reader.read_entry_kind()?;
            if tag_id == END_ID {
                break;
            }

            let len = reader.read_string_length()?;
            run(reader, Step::Key(len))?;

            NbtTag::walk_data(reader, tag_id, run)?;
        }

        Ok(())
    }

    pub(crate) fn deserialize_root<R: Read + Seek>(
        reader: &mut NbtReadHelper<R>,
    ) -> Result<NbtCompound, Error> {
        let tag_type_id = reader.read_root_kind()?;

        if tag_type_id != COMPOUND_ID {
            return Err(Error::NoRootCompound(tag_type_id));
        }

        reader.push_depth()?;
        let compound = Self::deserialize_content(reader)?;
        reader.pop_depth();
        Ok(compound)
    }

    pub fn deserialize_content<R: Read + Seek>(
        reader: &mut NbtReadHelper<R>,
    ) -> Result<NbtCompound, Error> {
        let mut child_tags = Vec::new();

        loop {
            let tag_id = reader.read_entry_kind()?;
            if tag_id == END_ID {
                break;
            }

            let name = get_nbt_string(reader)?;
            NbtTag::deserialize_data(reader, tag_id).map(|tag| child_tags.push((name, tag)))?;
        }

        Ok(NbtCompound {
            child_tags: fold_duplicate_keys(child_tags),
        })
    }

    pub fn serialize_content<W: Write>(&self, w: &mut WriteAdaptor<W>) -> Result<(), Error> {
        for (name, tag) in &self.child_tags {
            w.write_u8(tag.get_type_id())?;
            w.write_string(name)?;
            tag.serialize_data(w)?;
        }
        w.write_u8(END_ID)?;
        Ok(())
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

pub fn rest_after(r: &[u8], position: u64) -> mcrs_minecraft_wire::Result<&[u8]> {
    usize::try_from(position)
        .ok()
        .and_then(|position| r.get(position..))
        .ok_or_else(|| mcrs_minecraft_wire::ErrorKind::UnexpectedEnd.into())
}

impl Encode for NbtCompound {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        let mut writer = WriteAdaptor::new(SinkWriter(out));
        writer
            .write_u8(crate::COMPOUND_ID)
            .map_err(mcrs_minecraft_wire::Error::other)?;
        self.serialize_content(&mut writer)
            .map_err(mcrs_minecraft_wire::Error::other)
    }
}

impl Decode<'_> for NbtCompound {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let mut cursor = Cursor::new(*r);
        let compound = NbtCompound::deserialize_root(&mut NbtReadHelper::new(&mut cursor))
            .map_err(mcrs_minecraft_wire::Error::other)?;
        *r = rest_after(r, cursor.position())?;
        Ok(compound)
    }
}

impl Encode for NbtTag {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.serialize(&mut WriteAdaptor::new(SinkWriter(out)))
            .map_err(mcrs_minecraft_wire::Error::other)
    }
}

impl Decode<'_> for NbtTag {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let mut cursor = Cursor::new(*r);
        let tag = NbtTag::deserialize(&mut NbtReadHelper::new(&mut cursor))
            .map_err(mcrs_minecraft_wire::Error::other)?;
        *r = rest_after(r, cursor.position())?;
        Ok(tag)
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
