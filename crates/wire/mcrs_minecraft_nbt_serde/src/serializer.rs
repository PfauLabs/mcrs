use std::mem;

use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, Budget, COMPOUND_ID, DOUBLE_ID, Done, END_ID, EncodedTag, FLOAT_ID,
    Held, INT_ARRAY_ID, INT_ID, Kind, LARGEST_NUMBER, LONG_ARRAY_ID, LONG_ID, ListHead, MAX_DEPTH,
    NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG, SHORT_ID, STRING_ID,
    WriteError, Writer,
};
use serde::ser::{self, Impossible, Serialize};

use crate::ArrayKind;
use crate::error::{Failure, SerializeError as Error, tree_error};

pub fn write_network<T: Serialize + ?Sized>(value: &T, out: &mut Vec<u8>) -> Result<(), Error> {
    write_root(value, out, 1).map(|_| ())
}

pub fn write_file<T: Serialize + ?Sized>(value: &T, out: &mut Vec<u8>) -> Result<(), Error> {
    let start = out.len();
    let result = write_root(value, out, 3).and_then(|_| match out.get(start) {
        Some(&COMPOUND_ID) => Ok(()),
        Some(&END_ID) => Err(Error::AbsentRoot),
        _ => Err(Error::RootKind),
    });
    if result.is_err() {
        out.truncate(start);
    }
    result
}

pub fn levels_of<T: Serialize + ?Sized>(value: &T, scratch: &mut Vec<u8>) -> Result<u32, Error> {
    scratch.clear();
    write_root(value, scratch, 1)
}

fn write_root<T: Serialize + ?Sized>(
    value: &T,
    out: &mut Vec<u8>,
    head: u32,
) -> Result<u32, Error> {
    let mut writer = Writer::new(mem::take(out));
    let start = writer.start();
    let at = start + head;
    writer.put(start, [END_ID; 3]);
    match value.serialize(Value::new(&mut writer, at, 0)) {
        Ok(done) => {
            writer.put(start, [done.kind()]);
            let end = writer.store(at, done);
            let result;
            (*out, result) = writer.finish(end);
            result.map(|()| done.levels()).map_err(Error::from)
        }
        Err(failure) => {
            *out = writer.abandon();
            Err(failure.into())
        }
    }
}

pub fn to_nbt_tag<T: Serialize + ?Sized>(value: &T) -> Result<NbtTag, mcrs_minecraft_nbt::Error> {
    let mut bytes = Vec::new();
    write_network(value, &mut bytes).map_err(tree_error)?;
    let Some((&id, mut payload)) = bytes.split_first() else {
        return Ok(NbtTag::End);
    };
    let Some(kind) = Kind::from_id(id) else {
        return Ok(NbtTag::End);
    };
    EncodedTag::read_payload(&mut payload, kind, 0, &mut Budget::unlimited())
        .map_err(ser::Error::custom)
        .and_then(|tag| tag.to_tag().map_err(ser::Error::custom))
        .map_err(|error: Error| tree_error(error))
}

pub fn to_nbt_compound<T: Serialize + ?Sized>(
    value: &T,
) -> Result<NbtCompound, mcrs_minecraft_nbt::Error> {
    match to_nbt_tag(value)? {
        NbtTag::Compound(compound) => Ok(compound),
        other => Err(mcrs_minecraft_nbt::Error::NoRootCompound(
            other.get_type_id(),
        )),
    }
}

macro_rules! refuse {
    ($error:expr, $($name:ident($($argument:ty),*))*) => {$(
        fn $name(self, $(_: $argument),*) -> Result<Self::Ok, Self::Error> {
            Err(From::from($error))
        }
    )*};
}

struct Value<'w> {
    writer: &'w mut Writer,
    place: u64,
}

impl<'w> Value<'w> {
    #[inline(always)]
    fn new(writer: &'w mut Writer, at: u32, level: u32) -> Self {
        Self {
            writer,
            place: u64::from(at) | u64::from(level) << 32,
        }
    }

    #[inline(always)]
    fn at(&self) -> u32 {
        self.place as u32
    }

    #[inline(always)]
    fn next_level(&self) -> Result<u32, Failure> {
        let level = (self.place >> 32) as u32;
        if level >= MAX_DEPTH {
            return Err(WriteError::TooDeep.into());
        }
        Ok(level + 1)
    }

    #[inline(always)]
    fn number<const N: usize>(self, kind: u8, bytes: [u8; N]) -> Result<Done, Failure> {
        self.writer.hold_number(bytes);
        Ok(Done::stored(self.at(), kind, 0))
    }

    #[inline(always)]
    fn absent(self) -> Done {
        Done::stored(self.at(), END_ID, 0)
    }
}

macro_rules! numbers {
    ($($name:ident($type:ty) => $kind:ident)*) => {$(
        #[inline(always)]
        fn $name(self, value: $type) -> Result<Done, Failure> {
            self.number($kind, value.to_be_bytes())
        }
    )*};
}

impl<'w> ser::Serializer for Value<'w> {
    type Ok = Done;
    type Error = Failure;
    type SerializeSeq = Sequence<'w>;
    type SerializeTuple = Sequence<'w>;
    type SerializeTupleStruct = Sequence<'w>;
    type SerializeTupleVariant = Impossible<Done, Failure>;
    type SerializeMap = Entries<'w>;
    type SerializeStruct = Entries<'w>;
    type SerializeStructVariant = Impossible<Done, Failure>;

    numbers! {
        serialize_i8(i8) => BYTE_ID
        serialize_i16(i16) => SHORT_ID
        serialize_i32(i32) => INT_ID
        serialize_i64(i64) => LONG_ID
        serialize_u8(u8) => BYTE_ID
        serialize_u16(u16) => SHORT_ID
        serialize_u32(u32) => INT_ID
        serialize_u64(u64) => LONG_ID
    }

    #[inline(always)]
    fn serialize_bool(self, value: bool) -> Result<Done, Failure> {
        self.serialize_u8(value.into())
    }

    #[inline(always)]
    fn serialize_f32(self, value: f32) -> Result<Done, Failure> {
        self.number(FLOAT_ID, (value + 0.0).to_be_bytes())
    }

    #[inline(always)]
    fn serialize_f64(self, value: f64) -> Result<Done, Failure> {
        self.number(DOUBLE_ID, (value + 0.0).to_be_bytes())
    }

    #[inline(always)]
    fn serialize_str(self, value: &str) -> Result<Done, Failure> {
        let at = self.writer.text(self.at(), value)?;
        Ok(Done::stored(at, STRING_ID, 0))
    }

    #[inline(always)]
    fn serialize_bytes(self, value: &[u8]) -> Result<Done, Failure> {
        self.writer
            .put(self.at(), (value.len() as u32).to_be_bytes());
        let at = self.writer.bytes(self.at().wrapping_add(4), value);
        Ok(Done::stored(at, BYTE_ARRAY_ID, 0))
    }

    refuse! {
        Error::Unsupported,
        serialize_i128(i128)
        serialize_u128(u128)
    }

    #[inline(always)]
    fn serialize_char(self, value: char) -> Result<Done, Failure> {
        self.serialize_str(value.encode_utf8(&mut [0; 4]))
    }

    #[inline(always)]
    fn serialize_none(self) -> Result<Done, Failure> {
        Ok(self.absent().optional())
    }

    #[inline(always)]
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Done, Failure> {
        Ok(value.serialize(self)?.optional())
    }

    #[inline(always)]
    fn serialize_unit(self) -> Result<Done, Failure> {
        Ok(self.absent())
    }

    #[inline(always)]
    fn serialize_unit_struct(self, _: &'static str) -> Result<Done, Failure> {
        Ok(self.absent())
    }

    #[inline(always)]
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Done, Failure> {
        self.serialize_str(variant)
    }

    #[inline(always)]
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<Done, Failure> {
        value.serialize(self)
    }

    #[inline(always)]
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Done, Failure> {
        let (element, kind) = match variant {
            _ if name != NBT_ARRAY_TAG => return Err(Error::Unsupported.into()),
            NBT_BYTE_ARRAY_TAG => (ArrayKind::Byte, BYTE_ARRAY_ID),
            NBT_INT_ARRAY_TAG => (ArrayKind::Int, INT_ARRAY_ID),
            NBT_LONG_ARRAY_TAG => (ArrayKind::Long, LONG_ARRAY_ID),
            _ => return Err(Error::Unsupported.into()),
        };
        let start = self.at().wrapping_add(4);
        let end = value
            .serialize(Array {
                writer: self.writer,
                at: start,
                element,
            })?
            .at();
        let count = end.wrapping_sub(start) / element.width() as u32;
        self.writer.put(self.at(), count.to_be_bytes());
        Ok(Done::stored(end, kind, 0))
    }

    #[inline(always)]
    fn serialize_seq(self, _: Option<usize>) -> Result<Sequence<'w>, Failure> {
        let level = self.next_level()?;
        Ok(Sequence {
            list: self.writer.list(self.at(), level),
            at: self.at().wrapping_add(5),
            writer: self.writer,
        })
    }

    #[inline(always)]
    fn serialize_tuple(self, _: usize) -> Result<Sequence<'w>, Failure> {
        self.serialize_seq(None)
    }

    #[inline(always)]
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Sequence<'w>, Failure> {
        self.serialize_seq(None)
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Failure> {
        Err(Error::Unsupported.into())
    }

    #[inline(always)]
    fn serialize_map(self, _: Option<usize>) -> Result<Entries<'w>, Failure> {
        let level = self.next_level()?;
        Ok(Entries {
            at: self.at(),
            writer: self.writer,
            level,
            levels: 0,
            held: Held::EMPTY,
            entries: false,
            named: false,
            pending: None,
        })
    }

    #[inline(always)]
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Entries<'w>, Failure> {
        self.serialize_map(None)
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Failure> {
        Err(Error::Unsupported.into())
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

struct Sequence<'w> {
    writer: &'w mut Writer,
    at: u32,
    list: ListHead,
}

impl Sequence<'_> {
    #[inline(always)]
    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Failure> {
        let last = self.writer.last_record();
        let done = value.serialize(Value::new(self.writer, self.at, self.list.level()))?;
        self.at = self.list.push(self.writer, self.at, last, done)?;
        Ok(())
    }

    #[inline(always)]
    fn close(self) -> Done {
        self.list.close(self.writer, self.at)
    }
}

macro_rules! sequence {
    ($($trait:ident::$method:ident)*) => {$(
        impl ser::$trait for Sequence<'_> {
            type Ok = Done;
            type Error = Failure;

            #[inline(always)]
            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Failure> {
                self.push(value)
            }

            #[inline(always)]
            fn end(self) -> Result<Done, Failure> {
                Ok(self.close())
            }
        }
    )*};
}

sequence! {
    SerializeSeq::serialize_element
    SerializeTuple::serialize_element
    SerializeTupleStruct::serialize_field
}

struct Entries<'w> {
    writer: &'w mut Writer,
    at: u32,
    level: u32,
    levels: u32,
    held: Held,
    entries: bool,
    named: bool,
    pending: Option<u32>,
}

impl Entries<'_> {
    #[inline(always)]
    fn settle(&mut self) {
        self.held.flush(self.writer, &mut self.at);
    }

    #[inline(always)]
    fn count(&mut self, done: Done, named: bool) {
        self.levels = self.levels.max(done.levels());
        self.entries = true;
        self.named |= named;
    }

    #[inline(always)]
    fn put_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<u32, Failure> {
        if self.pending.is_some() {
            return Err(WriteError::KeyAndValue.into());
        }
        self.settle();
        let done = key.serialize(KeySerializer {
            writer: self.writer,
            at: self.at.wrapping_add(1),
        })?;
        Ok(done.at())
    }

    #[inline(always)]
    fn put_value<T: Serialize + ?Sized>(&mut self, at: u32, value: &T) -> Result<(), Failure> {
        let done = value.serialize(Value::new(self.writer, at, self.level))?;
        if done.kind() != END_ID {
            self.writer.put(self.at, [done.kind()]);
            self.count(done, at != self.at.wrapping_add(3));
            self.at = self.writer.store(at, done);
        }
        Ok(())
    }

    #[inline(always)]
    fn put_field<T: Serialize + ?Sized>(&mut self, key: &str, value: &T) -> Result<(), Failure> {
        let head = key.len() + 3;
        self.held.reserve(self.writer, &mut self.at, head);
        let at = self.at.wrapping_add((self.held.len() + head) as u32);
        let done = value.serialize(Value::new(self.writer, at, self.level))?;
        if done.kind() == END_ID {
            self.settle();
            return Ok(());
        }
        self.held.push_head(done.kind(), key);
        self.count(done, !key.is_empty());
        if size_of_val(value) <= LARGEST_NUMBER && done.is_number() {
            self.held.push_number(self.writer, &mut self.at, done);
            if done.is_optional() {
                self.settle();
            }
        } else {
            self.held.store_before(self.writer, self.at);
            self.held = Held::EMPTY;
            self.at = self.writer.store(at, done);
        }
        Ok(())
    }

    #[inline(always)]
    fn close(mut self) -> Result<Done, Failure> {
        if self.pending.is_some() {
            return Err(WriteError::KeyAndValue.into());
        }
        self.held.push_end(self.writer, &mut self.at);
        self.settle();
        let done = Done::stored(self.at, COMPOUND_ID, self.levels + 1);
        Ok(if self.entries && !self.named {
            done.wrapper_shaped()
        } else {
            done
        })
    }
}

impl ser::SerializeMap for Entries<'_> {
    type Ok = Done;
    type Error = Failure;

    #[inline(always)]
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Failure> {
        self.pending = Some(self.put_key(key)?);
        Ok(())
    }

    #[inline(always)]
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Failure> {
        let Some(at) = self.pending.take() else {
            return Err(WriteError::KeyAndValue.into());
        };
        self.put_value(at, value)
    }

    #[inline(always)]
    fn end(self) -> Result<Done, Failure> {
        self.close()
    }
}

impl ser::SerializeStruct for Entries<'_> {
    type Ok = Done;
    type Error = Failure;

    #[inline(always)]
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Failure> {
        if is_plain_key(key) {
            return self.put_field(key, value);
        }
        let at = self.put_key(key)?;
        self.put_value(at, value)
    }

    #[inline(always)]
    fn skip_field(&mut self, _: &'static str) -> Result<(), Failure> {
        self.settle();
        Ok(())
    }

    #[inline(always)]
    fn end(self) -> Result<Done, Failure> {
        self.close()
    }
}

#[inline(always)]
fn is_plain_key(key: &str) -> bool {
    let key = key.as_bytes();
    let mut index = 0;
    let mut plain = key.len() <= Held::LONGEST_KEY;
    while index < Held::LONGEST_KEY {
        plain &= key.get(index).is_none_or(|byte| byte.cast_signed() > 0);
        index += 1;
    }
    plain
}

struct KeySerializer<'w> {
    writer: &'w mut Writer,
    at: u32,
}

impl ser::Serializer for KeySerializer<'_> {
    type Ok = Done;
    type Error = Failure;
    type SerializeSeq = Impossible<Done, Failure>;
    type SerializeTuple = Impossible<Done, Failure>;
    type SerializeTupleStruct = Impossible<Done, Failure>;
    type SerializeTupleVariant = Impossible<Done, Failure>;
    type SerializeMap = Impossible<Done, Failure>;
    type SerializeStruct = Impossible<Done, Failure>;
    type SerializeStructVariant = Impossible<Done, Failure>;

    #[inline(always)]
    fn serialize_str(self, key: &str) -> Result<Done, Failure> {
        let at = self.writer.text(self.at, key)?;
        Ok(Done::stored(at, STRING_ID, 0))
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Done, Failure> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        key: &T,
    ) -> Result<Done, Failure> {
        key.serialize(self)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, key: &T) -> Result<Done, Failure> {
        key.serialize(self)
    }

    fn serialize_char(self, key: char) -> Result<Done, Failure> {
        self.serialize_str(key.encode_utf8(&mut [0; 4]))
    }

    refuse! {
        Error::KeyNotString,
        serialize_bool(bool)
        serialize_i8(i8)
        serialize_i16(i16)
        serialize_i32(i32)
        serialize_i64(i64)
        serialize_u8(u8)
        serialize_u16(u16)
        serialize_u32(u32)
        serialize_u64(u64)
        serialize_f32(f32)
        serialize_f64(f64)
        serialize_bytes(&[u8])
        serialize_unit_struct(&'static str)
    }

    fn serialize_none(self) -> Result<Done, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_unit(self) -> Result<Done, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Done, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Failure> {
        Err(Error::KeyNotString.into())
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

struct Array<'w> {
    writer: &'w mut Writer,
    at: u32,
    element: ArrayKind,
}

impl<'w> ser::Serializer for Array<'w> {
    type Ok = Done;
    type Error = Failure;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Impossible<Done, Failure>;
    type SerializeMap = Impossible<Done, Failure>;
    type SerializeStruct = Impossible<Done, Failure>;
    type SerializeStructVariant = Impossible<Done, Failure>;

    #[inline(always)]
    fn collect_seq<I>(self, items: I) -> Result<Done, Failure>
    where
        I: IntoIterator,
        I::Item: Serialize,
    {
        let items = items.into_iter();
        let Self {
            writer,
            at,
            element,
        } = self;
        let at = match element {
            ArrayKind::Byte => writer.items(at, items, |item| item.serialize(Element::<1>)),
            ArrayKind::Int => writer.items(at, items, |item| item.serialize(Element::<4>)),
            ArrayKind::Long => writer.items(at, items, |item| item.serialize(Element::<8>)),
        }?;
        Ok(Done::stored(at, END_ID, 0))
    }

    #[inline(always)]
    fn serialize_seq(self, _: Option<usize>) -> Result<Self, Failure> {
        Ok(self)
    }

    #[inline(always)]
    fn serialize_tuple(self, _: usize) -> Result<Self, Failure> {
        Ok(self)
    }

    #[inline(always)]
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Failure> {
        Ok(self)
    }

    #[inline(always)]
    fn serialize_bytes(self, bytes: &[u8]) -> Result<Done, Failure> {
        match self.element {
            ArrayKind::Byte => {
                let at = self.writer.bytes(self.at, bytes);
                Ok(Done::stored(at, END_ID, 0))
            }
            ArrayKind::Int | ArrayKind::Long => Err(Error::ArrayElement.into()),
        }
    }

    #[inline(always)]
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Done, Failure> {
        value.serialize(self)
    }

    #[inline(always)]
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<Done, Failure> {
        value.serialize(self)
    }

    refuse! {
        Error::ArrayElement,
        serialize_bool(bool)
        serialize_i8(i8)
        serialize_i16(i16)
        serialize_i32(i32)
        serialize_i64(i64)
        serialize_u8(u8)
        serialize_u16(u16)
        serialize_u32(u32)
        serialize_u64(u64)
        serialize_f32(f32)
        serialize_f64(f64)
        serialize_char(char)
        serialize_str(&str)
        serialize_none()
        serialize_unit()
        serialize_unit_struct(&'static str)
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<Done, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Done, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

impl Array<'_> {
    #[inline(always)]
    fn put<const N: usize>(&mut self, bytes: [u8; N]) {
        self.writer.put(self.at, bytes);
        self.at = self.at.wrapping_add(N as u32);
    }

    #[inline(always)]
    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Failure> {
        match self.element {
            ArrayKind::Byte => self.put(value.serialize(Element::<1>)?),
            ArrayKind::Int => self.put(value.serialize(Element::<4>)?),
            ArrayKind::Long => self.put(value.serialize(Element::<8>)?),
        }
        Ok(())
    }
}

macro_rules! array {
    ($($trait:ident::$method:ident)*) => {$(
        impl ser::$trait for Array<'_> {
            type Ok = Done;
            type Error = Failure;

            #[inline(always)]
            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Failure> {
                self.push(value)
            }

            #[inline(always)]
            fn end(self) -> Result<Done, Failure> {
                Ok(Done::stored(self.at, END_ID, 0))
            }
        }
    )*};
}

array! {
    SerializeSeq::serialize_element
    SerializeTuple::serialize_element
    SerializeTupleStruct::serialize_field
}

struct Element<const N: usize>;

impl<const N: usize> Element<N> {
    #[inline(always)]
    fn exact<const M: usize>(bytes: [u8; M]) -> Result<[u8; N], Failure> {
        if N != M {
            return Err(Error::ArrayElement.into());
        }
        let mut element = [0; N];
        for (to, from) in element.iter_mut().zip(bytes) {
            *to = from;
        }
        Ok(element)
    }
}

macro_rules! element {
    ($($name:ident($type:ty))*) => {$(
        #[inline(always)]
        fn $name(self, value: $type) -> Result<[u8; N], Failure> {
            Self::exact(value.to_be_bytes())
        }
    )*};
}

impl<const N: usize> ser::Serializer for Element<N> {
    type Ok = [u8; N];
    type Error = Failure;
    type SerializeSeq = Impossible<[u8; N], Failure>;
    type SerializeTuple = Impossible<[u8; N], Failure>;
    type SerializeTupleStruct = Impossible<[u8; N], Failure>;
    type SerializeTupleVariant = Impossible<[u8; N], Failure>;
    type SerializeMap = Impossible<[u8; N], Failure>;
    type SerializeStruct = Impossible<[u8; N], Failure>;
    type SerializeStructVariant = Impossible<[u8; N], Failure>;

    element! {
        serialize_i8(i8)
        serialize_i32(i32)
        serialize_i64(i64)
        serialize_u8(u8)
        serialize_u32(u32)
        serialize_u64(u64)
    }

    #[inline(always)]
    fn serialize_bool(self, value: bool) -> Result<[u8; N], Failure> {
        Self::exact([u8::from(value)])
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<[u8; N], Failure> {
        value.serialize(self)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<[u8; N], Failure> {
        value.serialize(self)
    }

    refuse! {
        Error::ArrayElement,
        serialize_i16(i16)
        serialize_u16(u16)
        serialize_f32(f32)
        serialize_f64(f64)
        serialize_char(char)
        serialize_str(&str)
        serialize_bytes(&[u8])
        serialize_none()
        serialize_unit()
        serialize_unit_struct(&'static str)
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<[u8; N], Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<[u8; N], Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Failure> {
        Err(Error::ArrayElement.into())
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}
