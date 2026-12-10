use mcrs_minecraft_nbt::NBT_ARRAY_TAG;
use serde::Deserializer;
use serde::de;
use serde::de::DeserializeSeed;
use serde::de::Visitor;
use serde::de::value::BorrowedStrDeserializer;
use serde::forward_to_deserialize_any;

use crate::tape::ARRAY;
use crate::tape::ARRAYS;
use crate::tape::BOOL;
use crate::tape::BYTES;
use crate::tape::F32;
use crate::tape::F64;
use crate::tape::I8;
use crate::tape::I16;
use crate::tape::I32;
use crate::tape::I64;
use crate::tape::MAP;
use crate::tape::NONE;
use crate::tape::SEQ;
use crate::tape::SOME;
use crate::tape::STR;
use crate::tape::TapeFault;
use crate::tape::U8;
use crate::tape::U16;
use crate::tape::U32;
use crate::tape::U64;
use crate::tape::UNIT;
use crate::tape::chunk;
use crate::tape::split;
use crate::tape::take;
use crate::tape::take_u32;

#[derive(Clone, Copy)]
pub(crate) struct TapeReader<'de>(pub(crate) &'de [u8]);

enum Token<'de> {
    Bool(bool),
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    F32(f32),
    F64(f64),
    Str(&'de str),
    Bytes(&'de [u8]),
    None,
    Some(&'de [u8]),
    Unit,
    Seq(Items<'de>),
    Map(Items<'de>),
    Array(ArrayAccess<'de>),
}

struct Items<'de> {
    body: &'de [u8],
    remaining: usize,
}

struct ArrayAccess<'de> {
    variant: &'static str,
    payload: &'de [u8],
}

impl<'de> TapeReader<'de> {
    fn bare(self) -> Self {
        let mut bytes = self.0;
        while let Some((&SOME, rest)) = bytes.split_first() {
            bytes = rest;
        }
        Self(bytes)
    }

    fn token(self) -> Result<Token<'de>, TapeFault> {
        let (&tag, mut rest) = self.0.split_first().ok_or(TapeFault)?;
        let input = &mut rest;
        let token = match tag {
            BOOL => Token::Bool(take(input, 1).ok_or(TapeFault)? != [0]),
            I8 => Token::I8(i8::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            I16 => Token::I16(i16::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            I32 => Token::I32(i32::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            I64 => Token::I64(i64::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            U8 => Token::U8(u8::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            U16 => Token::U16(u16::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            U32 => Token::U32(u32::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            U64 => Token::U64(u64::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            F32 => Token::F32(f32::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            F64 => Token::F64(f64::from_le_bytes(chunk(input).ok_or(TapeFault)?)),
            STR => {
                let length = take_u32(input).ok_or(TapeFault)?;
                let text = take(input, length).ok_or(TapeFault)?;
                Token::Str(core::str::from_utf8(text).map_err(|_| TapeFault)?)
            }
            BYTES => {
                let length = take_u32(input).ok_or(TapeFault)?;
                Token::Bytes(take(input, length).ok_or(TapeFault)?)
            }
            NONE => Token::None,
            SOME => Token::Some(rest),
            UNIT => Token::Unit,
            SEQ | MAP => {
                let length = take_u32(input).ok_or(TapeFault)?;
                let remaining = take_u32(input).ok_or(TapeFault)?;
                let body = take(input, length).ok_or(TapeFault)?;
                let items = Items { body, remaining };
                if tag == SEQ {
                    Token::Seq(items)
                } else {
                    Token::Map(items)
                }
            }
            ARRAY => {
                let [index] = chunk(input).ok_or(TapeFault)?;
                let variant = ARRAYS.get(usize::from(index)).ok_or(TapeFault)?;
                Token::Array(ArrayAccess {
                    variant,
                    payload: rest,
                })
            }
            _ => return Err(TapeFault),
        };
        Ok(token)
    }
}

impl<'de> Deserializer<'de> for TapeReader<'de> {
    type Error = TapeFault;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, TapeFault> {
        match self.token()? {
            Token::Bool(value) => visitor.visit_bool(value),
            Token::I8(value) => visitor.visit_i8(value),
            Token::I16(value) => visitor.visit_i16(value),
            Token::I32(value) => visitor.visit_i32(value),
            Token::I64(value) => visitor.visit_i64(value),
            Token::U8(value) => visitor.visit_u8(value),
            Token::U16(value) => visitor.visit_u16(value),
            Token::U32(value) => visitor.visit_u32(value),
            Token::U64(value) => visitor.visit_u64(value),
            Token::F32(value) => visitor.visit_f32(value),
            Token::F64(value) => visitor.visit_f64(value),
            Token::Str(value) => visitor.visit_borrowed_str(value),
            Token::Bytes(value) => visitor.visit_borrowed_bytes(value),
            Token::None => visitor.visit_none(),
            Token::Some(value) => TapeReader(value).deserialize_any(visitor),
            Token::Unit => visitor.visit_unit(),
            Token::Seq(items) => visitor.visit_seq(items),
            Token::Map(items) => visitor.visit_map(items),
            Token::Array(array) => TapeReader(array.payload).deserialize_any(visitor),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, TapeFault> {
        match self.token()? {
            Token::None => visitor.visit_none(),
            Token::Some(value) => visitor.visit_some(TapeReader(value)),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, TapeFault> {
        let bare = self.bare();
        match bare.token()? {
            Token::Array(array) if name == NBT_ARRAY_TAG => visitor.visit_enum(array),
            _ => visitor.visit_newtype_struct(bare),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, TapeFault> {
        let bare = self.bare();
        match bare.token()? {
            Token::Str(variant) => visitor.visit_enum(BorrowedStrDeserializer::new(variant)),
            Token::Array(array) => visitor.visit_enum(array),
            _ => bare.deserialize_any(visitor),
        }
    }

    fn is_human_readable(&self) -> bool {
        false
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        unit unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}

impl<'de> de::SeqAccess<'de> for Items<'de> {
    type Error = TapeFault;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, TapeFault> {
        let Some(remaining) = self.remaining.checked_sub(1) else {
            return Ok(None);
        };
        self.remaining = remaining;
        let item = split(&mut self.body).ok_or(TapeFault)?;
        seed.deserialize(TapeReader(item)).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.remaining)
    }
}

impl<'de> de::MapAccess<'de> for Items<'de> {
    type Error = TapeFault;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, TapeFault> {
        de::SeqAccess::next_element_seed(self, seed)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, TapeFault> {
        let value = split(&mut self.body).ok_or(TapeFault)?;
        seed.deserialize(TapeReader(value))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.remaining)
    }
}

impl<'de> de::EnumAccess<'de> for ArrayAccess<'de> {
    type Error = TapeFault;
    type Variant = TapeReader<'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, TapeReader<'de>), TapeFault> {
        let variant = seed.deserialize(BorrowedStrDeserializer::new(self.variant))?;
        Ok((variant, TapeReader(self.payload)))
    }
}

impl<'de> de::VariantAccess<'de> for TapeReader<'de> {
    type Error = TapeFault;

    fn unit_variant(self) -> Result<(), TapeFault> {
        Err(TapeFault)
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, TapeFault> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        _visitor: V,
    ) -> Result<V::Value, TapeFault> {
        Err(TapeFault)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, TapeFault> {
        Err(TapeFault)
    }
}
