use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG,
    NBT_LONG_ARRAY_TAG, ReadError, SHORT_ID, STRING_ID, StrRef,
};
use serde::de::{self, DeserializeSeed, Visitor};
use serde::forward_to_deserialize_any;
use std::marker::PhantomData;

use crate::error::{Error, MISMATCH};
use crate::list::NBT_LIST_TAG;
use crate::walk_access::{Entries, Items, Scalars, Variant};
use crate::walk_reader::{Num, Reader, visit_text, width};

pub(crate) struct Value<'r, 'de> {
    pub(crate) reader: &'r mut Reader<'de>,
    pub(crate) id: u8,
}

#[derive(Clone, Copy)]
pub(crate) struct Scalar<E>(pub(crate) Num, pub(crate) PhantomData<E>);

impl<'r, 'de> Value<'r, 'de> {
    #[inline(always)]
    fn claim(self) -> (&'r mut Reader<'de>, u8) {
        self.reader.pending = END_ID;
        (self.reader, self.id)
    }

    #[inline(always)]
    fn scalar(self) -> Result<Scalar<Error>, Self> {
        if !matches!(self.id, BYTE_ID..=DOUBLE_ID) {
            return Err(self);
        }
        let (reader, id) = self.claim();
        reader.bytes += width(id) as u64;
        match reader.number(id) {
            Ok(number) => Ok(Scalar(number, PhantomData)),
            Err(_) => Err(Value { reader, id: END_ID }),
        }
    }

    #[inline]
    fn seq<V: Visitor<'de>>(
        reader: &'r mut Reader<'de>,
        id: u8,
        visitor: V,
    ) -> Result<V::Value, Error> {
        match id {
            BYTE_ARRAY_ID => {
                let payload = reader.array(1)?;
                visitor.visit_seq(Scalars::<BYTE_ID>::new(payload))
            }
            INT_ARRAY_ID => {
                let payload = reader.array(4)?;
                visitor.visit_seq(Scalars::<INT_ID>::new(payload))
            }
            LONG_ARRAY_ID => {
                let payload = reader.array(8)?;
                visitor.visit_seq(Scalars::<LONG_ID>::new(payload))
            }
            _ => Self::list(reader, visitor),
        }
    }

    fn list<V: Visitor<'de>>(reader: &mut Reader<'de>, visitor: V) -> Result<V::Value, Error> {
        let mark = reader.mark();
        let value = Self::elements(&mut *reader, visitor);
        if value.is_err() {
            reader.recover(mark, LIST_ID);
        }
        value
    }

    #[inline]
    fn elements<V: Visitor<'de>>(reader: &mut Reader<'de>, visitor: V) -> Result<V::Value, Error> {
        reader.enter()?;
        let [element] = reader.take()?;
        let count = reader.count()?;
        reader.bytes += 5 + 4 * count as u64;
        if count != 0 && element == END_ID {
            let count = i32::try_from(count).unwrap_or(i32::MAX);
            return Err(reader.fail(ReadError::EndList(count)));
        }
        if count != 0 && !(BYTE_ID..=LONG_ARRAY_ID).contains(&element) {
            return Err(reader.fail(ReadError::UnknownKind(element)));
        }
        reader.tags += count as u64;
        reader.within_budget()?;
        if count != 0 && (BYTE_ID..=DOUBLE_ID).contains(&element) {
            let Some(length) = count.checked_mul(width(element)) else {
                return Err(reader.fail(ReadError::UnexpectedEnd));
            };
            let payload = reader.slice(length)?;
            reader.bytes += length as u64;
            reader.within_budget()?;
            reader.leave();
            return match element {
                BYTE_ID => visitor.visit_seq(Scalars::<BYTE_ID>::new(payload)),
                SHORT_ID => visitor.visit_seq(Scalars::<SHORT_ID>::new(payload)),
                INT_ID => visitor.visit_seq(Scalars::<INT_ID>::new(payload)),
                LONG_ID => visitor.visit_seq(Scalars::<LONG_ID>::new(payload)),
                FLOAT_ID => visitor.visit_seq(Scalars::<FLOAT_ID>::new(payload)),
                _ => visitor.visit_seq(Scalars::<DOUBLE_ID>::new(payload)),
            };
        }
        if count > reader.input.len() {
            return Err(reader.fail(ReadError::UnexpectedEnd));
        }
        let hint = reader.allow(count);
        let mut items = Items {
            reader: &mut *reader,
            id: element,
            left: count,
            hint,
        };
        let value = visitor.visit_seq(&mut items)?;
        items.drain()?;
        reader.leave();
        Ok(value)
    }

    fn compound<V: Visitor<'de>>(
        reader: &mut Reader<'de>,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let mark = reader.mark();
        let value = Self::entries(&mut *reader, fields, visitor);
        if value.is_err() {
            reader.recover(mark, COMPOUND_ID);
        }
        value
    }

    #[inline]
    fn entries<V: Visitor<'de>>(
        reader: &mut Reader<'de>,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        reader.enter()?;
        let mut entries = Entries::new(reader, fields);
        let value = visitor.visit_map(&mut entries)?;
        entries.drain()?;
        reader.within_budget()?;
        reader.leave();
        Ok(value)
    }
}

macro_rules! scalar_or_any {
    ($($method:ident)*) => {$(
        #[inline]
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self.scalar() {
                Ok(scalar) => scalar.$method(visitor),
                Err(value) => value.deserialize_any(visitor),
            }
        }
    )*};
}

impl<'de> de::Deserializer<'de> for Value<'_, 'de> {
    type Error = Error;

    scalar_or_any!(
        deserialize_bool
        deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64
        deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64
        deserialize_f32 deserialize_f64
    );

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if matches!(self.id, BYTE_ID..=DOUBLE_ID) {
            return match self.scalar() {
                Ok(scalar) => scalar.deserialize_any(visitor),
                Err(value) => Err(value.reader.fail(ReadError::UnexpectedEnd)),
            };
        }
        let (reader, id) = self.claim();
        match id {
            STRING_ID => {
                let text = reader.text()?;
                visit_text(text, visitor)
            }
            COMPOUND_ID => Self::compound(reader, &[], visitor),
            BYTE_ARRAY_ID | LIST_ID | INT_ARRAY_ID | LONG_ARRAY_ID => {
                Self::seq(reader, id, visitor)
            }
            _ => Err(reader.fail(ReadError::UnknownKind(id))),
        }
    }

    #[inline]
    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.id != STRING_ID {
            return self.deserialize_any(visitor);
        }
        let (reader, _) = self.claim();
        let text = reader.text()?;
        visit_text(text, visitor)
    }

    #[inline]
    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    #[inline]
    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    #[inline]
    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    #[inline]
    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let element = match self.id {
            BYTE_ARRAY_ID => 1,
            INT_ARRAY_ID => 4,
            LONG_ARRAY_ID => 8,
            _ => return self.deserialize_any(visitor),
        };
        let (reader, _) = self.claim();
        let payload = reader.array(element)?;
        visitor.visit_borrowed_bytes(payload)
    }

    #[inline]
    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_bytes(visitor)
    }

    #[inline]
    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.id {
            BYTE_ARRAY_ID | LIST_ID | INT_ARRAY_ID | LONG_ARRAY_ID => {
                let (reader, id) = self.claim();
                Self::seq(reader, id, visitor)
            }
            _ => self.deserialize_any(visitor),
        }
    }

    #[inline]
    fn deserialize_tuple<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    #[inline]
    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    #[inline]
    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.id != COMPOUND_ID {
            return self.deserialize_any(visitor);
        }
        let (reader, _) = self.claim();
        Self::compound(reader, &[], visitor)
    }

    #[inline]
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        if self.id != COMPOUND_ID {
            return self.deserialize_any(visitor);
        }
        let (reader, _) = self.claim();
        Self::compound(reader, fields, visitor)
    }

    #[inline]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_ignored_any(visitor)
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_ignored_any(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let (reader, id) = self.claim();
        reader.skip(id)?;
        visitor.visit_unit()
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        if name == NBT_LIST_TAG && self.id == LIST_ID {
            let before = self.reader.input;
            self.reader.skip_pending()?;
            let length = before.len() - self.reader.input.len();
            return visitor.visit_borrowed_bytes(before.get(..length).unwrap_or_default());
        }
        if name != NBT_ARRAY_TAG {
            return visitor.visit_newtype_struct(self);
        }
        let (variant, element) = match self.id {
            BYTE_ARRAY_ID => (NBT_BYTE_ARRAY_TAG, BYTE_ID),
            INT_ARRAY_ID => (NBT_INT_ARRAY_TAG, INT_ID),
            LONG_ARRAY_ID => (NBT_LONG_ARRAY_TAG, LONG_ID),
            _ => return visitor.visit_newtype_struct(self),
        };
        let (reader, _) = self.claim();
        let bytes = reader.array(width(element))?;
        let payload = Payload { bytes, element };
        visitor.visit_enum(Variant::Array { variant, payload })
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self.id {
            STRING_ID => {
                let (reader, _) = self.claim();
                let text = reader.text()?;
                visitor.visit_enum(Variant::Unit(text))
            }
            COMPOUND_ID => {
                let (reader, _) = self.claim();
                let mark = reader.mark();
                let value = Variant::read(&mut *reader, visitor);
                if value.is_err() {
                    reader.recover(mark, COMPOUND_ID);
                }
                value
            }
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_i128<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(Error::mismatch())
    }

    fn deserialize_u128<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(Error::mismatch())
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

impl<E> Scalar<E> {
    #[inline(always)]
    fn long(self) -> i64 {
        match self.0 {
            Num::Byte(value) => value.into(),
            Num::Short(value) => value.into(),
            Num::Int(value) => value.into(),
            Num::Long(value) => value,
            Num::Float(value) => value as i64,
            Num::Double(value) => value as i64,
        }
    }

    #[inline(always)]
    fn int(self) -> i32 {
        match self.0 {
            Num::Byte(value) => value.into(),
            Num::Short(value) => value.into(),
            Num::Int(value) => value,
            Num::Long(value) => value as i32,
            Num::Float(value) => value as i32,
            Num::Double(value) => value as i32,
        }
    }

    #[inline(always)]
    fn double(self) -> f64 {
        let value = match self.0 {
            Num::Float(value) => value.into(),
            Num::Double(value) => value,
            _ => self.long() as f64,
        };
        if value == 0.0 { 0.0 } else { value }
    }

    #[inline(always)]
    fn float(self) -> f32 {
        let value = match self.0 {
            Num::Float(value) => value,
            Num::Double(value) => value as f32,
            _ => self.long() as f32,
        };
        if value == 0.0 { 0.0 } else { value }
    }

    #[inline(always)]
    fn truth(self) -> bool {
        match self.0 {
            Num::Float(value) => value != 0.0,
            Num::Double(value) => value != 0.0,
            _ => self.long() != 0,
        }
    }
}

macro_rules! convert {
    ($($method:ident $visit:ident |$scalar:ident| $value:expr;)*) => {$(
        #[inline(always)]
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
            let $scalar = self;
            visitor.$visit($value)
        }
    )*};
}

impl<'de, E: de::Error> de::Deserializer<'de> for Scalar<E> {
    type Error = E;

    convert! {
        deserialize_bool visit_bool |scalar| scalar.truth();
        deserialize_i8 visit_i8 |scalar| scalar.int() as i8;
        deserialize_i16 visit_i16 |scalar| scalar.int() as i16;
        deserialize_i32 visit_i32 |scalar| scalar.int();
        deserialize_i64 visit_i64 |scalar| scalar.long();
        deserialize_u8 visit_u8 |scalar| scalar.int() as u8;
        deserialize_u16 visit_u16 |scalar| scalar.int() as u16;
        deserialize_u32 visit_u32 |scalar| scalar.int() as u32;
        deserialize_u64 visit_u64 |scalar| scalar.long() as u64;
        deserialize_f32 visit_f32 |scalar| scalar.float();
        deserialize_f64 visit_f64 |scalar| scalar.double();
    }

    #[inline]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        match self.0 {
            Num::Byte(value) => visitor.visit_i8(value),
            Num::Short(value) => visitor.visit_i16(value),
            Num::Int(value) => visitor.visit_i32(value),
            Num::Long(value) => visitor.visit_i64(value),
            Num::Float(_) => visitor.visit_f32(self.float()),
            Num::Double(_) => visitor.visit_f64(self.double()),
        }
    }

    #[inline]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        visitor.visit_some(self)
    }

    #[inline]
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, E> {
        visitor.visit_newtype_struct(self)
    }

    #[inline]
    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        visitor.visit_unit()
    }

    fn deserialize_i128<V: Visitor<'de>>(self, _: V) -> Result<V::Value, E> {
        Err(E::custom(MISMATCH))
    }

    fn deserialize_u128<V: Visitor<'de>>(self, _: V) -> Result<V::Value, E> {
        Err(E::custom(MISMATCH))
    }

    forward_to_deserialize_any! {
        char str string bytes byte_buf unit unit_struct seq tuple tuple_struct map struct enum
        identifier
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

pub(crate) struct Key<'de>(pub(crate) StrRef<'de>);

impl<'de> de::Deserializer<'de> for Key<'de> {
    type Error = Error;

    #[inline]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visit_text(self.0, visitor)
    }

    #[inline]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    #[inline]
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_enum(Variant::Unit(self.0))
    }

    fn deserialize_char<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(Error::mismatch())
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 str string bytes byte_buf unit
        unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}

pub(crate) struct Payload<'de> {
    pub(crate) bytes: &'de [u8],
    pub(crate) element: u8,
}

impl<'de> de::Deserializer<'de> for Payload<'de> {
    type Error = Error;

    #[inline]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_borrowed_bytes(self.bytes)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.element {
            BYTE_ID => visitor.visit_seq(Scalars::<BYTE_ID>::new(self.bytes)),
            INT_ID => visitor.visit_seq(Scalars::<INT_ID>::new(self.bytes)),
            _ => visitor.visit_seq(Scalars::<LONG_ID>::new(self.bytes)),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct tuple tuple_struct map struct enum identifier
        ignored_any
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

pub(crate) fn element<'de, S: DeserializeSeed<'de>>(
    reader: &mut Reader<'de>,
    id: u8,
    seed: S,
) -> Result<S::Value, Error> {
    reader.pending = id;
    let value = seed.deserialize(Value {
        reader: &mut *reader,
        id,
    })?;
    reader.skip_pending()?;
    Ok(value)
}
