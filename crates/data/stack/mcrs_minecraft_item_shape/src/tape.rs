use alloc::vec::Vec;
use core::fmt;
use core::fmt::Display;
use core::ops::Range;

use mcrs_minecraft_nbt::NBT_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_BYTE_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_INT_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_LONG_ARRAY_TAG;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::ErrorKind;
use mcrs_minecraft_wire::VarInt;
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;
use serde::de;
use serde::de::DeserializeSeed;
use serde::de::Visitor;
use serde::de::value::BorrowedStrDeserializer;
use serde::forward_to_deserialize_any;
use serde::ser;
use serde::ser::Impossible;
use serde::ser::SerializeMap;
use serde::ser::SerializeSeq;

use crate::shape_error::ShapeError;

pub(crate) const BOOL: u8 = 0;
pub(crate) const I8: u8 = 1;
pub(crate) const I16: u8 = 2;
pub(crate) const I32: u8 = 3;
pub(crate) const I64: u8 = 4;
pub(crate) const U8: u8 = 5;
pub(crate) const U16: u8 = 6;
pub(crate) const U32: u8 = 7;
pub(crate) const U64: u8 = 8;
pub(crate) const F32: u8 = 9;
pub(crate) const F64: u8 = 10;
pub(crate) const STR: u8 = 11;
pub(crate) const BYTES: u8 = 12;
pub(crate) const NONE: u8 = 13;
pub(crate) const SOME: u8 = 14;
pub(crate) const UNIT: u8 = 15;
pub(crate) const SEQ: u8 = 16;
pub(crate) const MAP: u8 = 17;
pub(crate) const ARRAY: u8 = 18;

const HEAD: usize = 2 * U32_BYTES;
pub(crate) const U32_BYTES: usize = 4;

pub(crate) const ARRAYS: [&str; 3] = [NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG];
const BAD_TAPE: &str = "the tape is malformed";

fn malformed() -> de::value::Error {
    de::Error::custom(ShapeError::Malformed)
}

struct Recorder<'o> {
    output: &'o mut Vec<u8>,
}

impl<'o> Recorder<'o> {
    fn token(self, tag: u8, bytes: &[u8]) -> Result<(), ShapeError> {
        self.output.push(tag);
        self.output.extend_from_slice(bytes);
        Ok(())
    }

    fn length(self, tag: u8, bytes: &[u8]) -> Result<(), ShapeError> {
        let length = u32::try_from(bytes.len()).map_err(|_| ShapeError::Malformed)?;
        self.output.push(tag);
        self.output.extend_from_slice(&length.to_le_bytes());
        self.output.extend_from_slice(bytes);
        Ok(())
    }

    fn open(self, tag: u8) -> Open<'o> {
        self.output.push(tag);
        let start = self.output.len();
        self.output.extend_from_slice(&[0; HEAD]);
        Open {
            output: self.output,
            start,
            count: 0,
        }
    }
}

struct Open<'o> {
    output: &'o mut Vec<u8>,
    start: usize,
    count: u32,
}

fn entry(output: &[u8], at: usize) -> Option<(usize, usize)> {
    let mut rest = output.get(at..)?;
    let value = at.checked_add(split_value(&mut rest)?.len())?;
    let end = value.checked_add(split_value(&mut rest)?.len())?;
    Some((value, end))
}

impl Open<'_> {
    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ShapeError> {
        value.serialize(Recorder {
            output: self.output,
        })
    }

    fn keep_last_keys(&mut self) -> Result<(), ShapeError> {
        let body = self.start.checked_add(HEAD).ok_or(ShapeError::Malformed)?;
        let mut cursor = body;
        while cursor < self.output.len() {
            let (value, end) = entry(self.output, cursor).ok_or(ShapeError::Malformed)?;
            let Some(earlier) = self.earlier_value(body, cursor, value)? else {
                cursor = end;
                continue;
            };
            let length = end.checked_sub(value).ok_or(ShapeError::Malformed)?;
            let removed = earlier
                .end
                .checked_sub(earlier.start)
                .ok_or(ShapeError::Malformed)?;
            self.output.drain(cursor..value);
            let moved = cursor.checked_add(length).ok_or(ShapeError::Malformed)?;
            self.output
                .get_mut(earlier.start..moved)
                .ok_or(ShapeError::Malformed)?
                .rotate_right(length);
            let old = earlier
                .start
                .checked_add(length)
                .ok_or(ShapeError::Malformed)?;
            let old_end = old.checked_add(removed).ok_or(ShapeError::Malformed)?;
            self.output.drain(old..old_end);
            cursor = moved.checked_sub(removed).ok_or(ShapeError::Malformed)?;
            self.count = self.count.checked_sub(1).ok_or(ShapeError::Malformed)?;
        }
        Ok(())
    }

    fn earlier_value(
        &self,
        body: usize,
        key: usize,
        value: usize,
    ) -> Result<Option<Range<usize>>, ShapeError> {
        let name = self.output.get(key..value).ok_or(ShapeError::Malformed)?;
        let mut cursor = body;
        while cursor < key {
            let (start, end) = entry(self.output, cursor).ok_or(ShapeError::Malformed)?;
            if self.output.get(cursor..start) == Some(name) {
                return Ok(Some(start..end));
            }
            cursor = end;
        }
        Ok(None)
    }

    fn close(self) -> Result<(), ShapeError> {
        let end = self.start.checked_add(HEAD).ok_or(ShapeError::Malformed)?;
        let body = self
            .output
            .len()
            .checked_sub(end)
            .ok_or(ShapeError::Malformed)?;
        let body = u32::try_from(body).map_err(|_| ShapeError::Malformed)?;
        let head = self
            .output
            .get_mut(self.start..end)
            .ok_or(ShapeError::Malformed)?;
        let (length, count) = head
            .split_at_mut_checked(U32_BYTES)
            .ok_or(ShapeError::Malformed)?;
        length.copy_from_slice(&body.to_le_bytes());
        count.copy_from_slice(&self.count.to_le_bytes());
        Ok(())
    }
}

struct StrWriter<'o> {
    output: &'o mut Vec<u8>,
}

impl fmt::Write for StrWriter<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.output.extend_from_slice(text.as_bytes());
        Ok(())
    }
}

impl<'o> Serializer for Recorder<'o> {
    type Ok = ();
    type Error = ShapeError;
    type SerializeSeq = Open<'o>;
    type SerializeTuple = Open<'o>;
    type SerializeTupleStruct = Open<'o>;
    type SerializeTupleVariant = Impossible<(), ShapeError>;
    type SerializeMap = Open<'o>;
    type SerializeStruct = Open<'o>;
    type SerializeStructVariant = Impossible<(), ShapeError>;

    fn is_human_readable(&self) -> bool {
        false
    }

    fn serialize_bool(self, value: bool) -> Result<(), ShapeError> {
        self.token(BOOL, &[u8::from(value)])
    }

    fn serialize_i8(self, value: i8) -> Result<(), ShapeError> {
        self.token(I8, &value.to_le_bytes())
    }

    fn serialize_i16(self, value: i16) -> Result<(), ShapeError> {
        self.token(I16, &value.to_le_bytes())
    }

    fn serialize_i32(self, value: i32) -> Result<(), ShapeError> {
        self.token(I32, &value.to_le_bytes())
    }

    fn serialize_i64(self, value: i64) -> Result<(), ShapeError> {
        self.token(I64, &value.to_le_bytes())
    }

    fn serialize_u8(self, value: u8) -> Result<(), ShapeError> {
        self.token(U8, &value.to_le_bytes())
    }

    fn serialize_u16(self, value: u16) -> Result<(), ShapeError> {
        self.token(U16, &value.to_le_bytes())
    }

    fn serialize_u32(self, value: u32) -> Result<(), ShapeError> {
        self.token(U32, &value.to_le_bytes())
    }

    fn serialize_u64(self, value: u64) -> Result<(), ShapeError> {
        self.token(U64, &value.to_le_bytes())
    }

    fn serialize_f32(self, value: f32) -> Result<(), ShapeError> {
        self.token(F32, &value.to_le_bytes())
    }

    fn serialize_f64(self, value: f64) -> Result<(), ShapeError> {
        self.token(F64, &value.to_le_bytes())
    }

    fn serialize_char(self, value: char) -> Result<(), ShapeError> {
        let mut buffer = [0; 4];
        self.serialize_str(value.encode_utf8(&mut buffer))
    }

    fn serialize_str(self, value: &str) -> Result<(), ShapeError> {
        self.length(STR, value.as_bytes())
    }

    fn collect_str<T: Display + ?Sized>(self, value: &T) -> Result<(), ShapeError> {
        self.output.push(STR);
        let start = self.output.len();
        self.output.extend_from_slice(&[0; U32_BYTES]);
        fmt::write(
            &mut StrWriter {
                output: self.output,
            },
            format_args!("{value}"),
        )
        .map_err(|_| ShapeError::Malformed)?;
        let end = start.checked_add(U32_BYTES).ok_or(ShapeError::Malformed)?;
        let length = self
            .output
            .len()
            .checked_sub(end)
            .ok_or(ShapeError::Malformed)?;
        let length = u32::try_from(length).map_err(|_| ShapeError::Malformed)?;
        self.output
            .get_mut(start..end)
            .ok_or(ShapeError::Malformed)?
            .copy_from_slice(&length.to_le_bytes());
        Ok(())
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<(), ShapeError> {
        self.length(BYTES, value)
    }

    fn serialize_none(self) -> Result<(), ShapeError> {
        self.token(NONE, &[])
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), ShapeError> {
        self.output.push(SOME);
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), ShapeError> {
        self.token(UNIT, &[])
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), ShapeError> {
        self.serialize_unit()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<(), ShapeError> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), ShapeError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), ShapeError> {
        if name != NBT_ARRAY_TAG {
            return Err(ShapeError::Malformed);
        }
        let index = ARRAYS
            .iter()
            .position(|known| *known == variant)
            .and_then(|index| u8::try_from(index).ok())
            .ok_or(ShapeError::Malformed)?;
        self.output.push(ARRAY);
        self.output.push(index);
        value.serialize(self)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Open<'o>, ShapeError> {
        Ok(self.open(SEQ))
    }

    fn serialize_tuple(self, _len: usize) -> Result<Open<'o>, ShapeError> {
        Ok(self.open(SEQ))
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Open<'o>, ShapeError> {
        Ok(self.open(SEQ))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, ShapeError> {
        Err(ShapeError::Malformed)
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Open<'o>, ShapeError> {
        Ok(self.open(MAP))
    }

    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Open<'o>, ShapeError> {
        Ok(self.open(MAP))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, ShapeError> {
        Err(ShapeError::Malformed)
    }
}

impl SerializeSeq for Open<'_> {
    type Ok = ();
    type Error = ShapeError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ShapeError> {
        self.count = self.count.checked_add(1).ok_or(ShapeError::Malformed)?;
        self.item(value)
    }

    fn end(self) -> Result<(), ShapeError> {
        self.close()
    }
}

impl ser::SerializeTuple for Open<'_> {
    type Ok = ();
    type Error = ShapeError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ShapeError> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), ShapeError> {
        self.close()
    }
}

impl ser::SerializeTupleStruct for Open<'_> {
    type Ok = ();
    type Error = ShapeError;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ShapeError> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), ShapeError> {
        self.close()
    }
}

impl SerializeMap for Open<'_> {
    type Ok = ();
    type Error = ShapeError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), ShapeError> {
        self.count = self.count.checked_add(1).ok_or(ShapeError::Malformed)?;
        self.item(key)
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ShapeError> {
        self.item(value)
    }

    fn end(mut self) -> Result<(), ShapeError> {
        self.keep_last_keys()?;
        self.close()
    }
}

impl ser::SerializeStruct for Open<'_> {
    type Ok = ();
    type Error = ShapeError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), ShapeError> {
        SerializeMap::serialize_entry(self, key, value)
    }

    fn end(self) -> Result<(), ShapeError> {
        self.close()
    }
}

pub(crate) fn take<'a>(input: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (head, rest) = input.split_at_checked(length)?;
    *input = rest;
    Some(head)
}

pub(crate) fn take_u32(input: &mut &[u8]) -> Option<usize> {
    let (head, rest) = input.split_first_chunk::<4>()?;
    *input = rest;
    usize::try_from(u32::from_le_bytes(*head)).ok()
}

fn split_value<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let whole = *input;
    let mut rest = whole;
    let (&tag, tail) = rest.split_first()?;
    rest = tail;
    let width = match tag {
        BOOL | I8 | U8 => 1,
        I16 | U16 => 2,
        I32 | U32 | F32 => 4,
        I64 | U64 | F64 => 8,
        NONE | UNIT => 0,
        STR | BYTES => take_u32(&mut rest)?,
        SOME => {
            split_value(&mut rest)?;
            0
        }
        ARRAY => {
            take(&mut rest, 1)?;
            split_value(&mut rest)?;
            0
        }
        SEQ | MAP => {
            let length = take_u32(&mut rest)?;
            take(&mut rest, U32_BYTES)?;
            length
        }
        _ => return None,
    };
    take(&mut rest, width)?;
    let used = whole.len().checked_sub(rest.len())?;
    let value = whole.get(..used)?;
    *input = rest;
    Some(value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextTape<'a>(&'a [u8], TapeForm);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TapeForm {
    Binary,
    Json,
}

impl Serialize for TextTape<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let bad = || ser::Error::custom(BAD_TAPE);
        let (&tag, mut rest) = self.0.split_first().ok_or_else(bad)?;
        let input = &mut rest;
        match tag {
            BOOL => serializer.serialize_bool(take(input, 1).ok_or_else(bad)? != [0]),
            I8 => serializer.serialize_i8(i8::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            I16 => serializer.serialize_i16(i16::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            I32 => serializer.serialize_i32(i32::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            I64 => serializer.serialize_i64(i64::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            U8 => serializer.serialize_u8(u8::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            U16 => serializer.serialize_u16(u16::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            U32 => serializer.serialize_u32(u32::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            U64 => serializer.serialize_u64(u64::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            F32 => serializer.serialize_f32(f32::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            F64 => serializer.serialize_f64(f64::from_le_bytes(chunk(input).ok_or_else(bad)?)),
            STR => {
                let length = take_u32(input).ok_or_else(bad)?;
                let text = core::str::from_utf8(take(input, length).ok_or_else(bad)?)
                    .map_err(|_| bad())?;
                serializer.serialize_str(text)
            }
            BYTES => {
                let length = take_u32(input).ok_or_else(bad)?;
                serializer.serialize_bytes(take(input, length).ok_or_else(bad)?)
            }
            NONE => serializer.serialize_none(),
            UNIT => serializer.serialize_unit(),
            SOME => serializer.serialize_some(&TextTape(input, self.1)),
            ARRAY => {
                let [index] = chunk(input).ok_or_else(bad)?;
                let variant = ARRAYS.get(usize::from(index)).ok_or_else(bad)?;
                serializer.serialize_newtype_variant(
                    NBT_ARRAY_TAG,
                    u32::from(index),
                    variant,
                    &TextTape(input, self.1),
                )
            }
            SEQ => {
                let length = take_u32(input).ok_or_else(bad)?;
                let count = take_u32(input).ok_or_else(bad)?;
                let mut body = take(input, length).ok_or_else(bad)?;
                let mut seq = serializer.serialize_seq(Some(count))?;
                for _ in 0..count {
                    seq.serialize_element(&TextTape(
                        split_value(&mut body).ok_or_else(bad)?,
                        self.1,
                    ))?;
                }
                seq.end()
            }
            MAP => {
                let length = take_u32(input).ok_or_else(bad)?;
                let count = take_u32(input).ok_or_else(bad)?;
                let mut body = take(input, length).ok_or_else(bad)?;
                let mut map = serializer.serialize_map(Some(count))?;
                for _ in 0..count {
                    let key = split_value(&mut body).ok_or_else(bad)?;
                    let value = split_value(&mut body).ok_or_else(bad)?;
                    map.serialize_entry(&TextTape(key, self.1), &TextTape(value, self.1))?;
                }
                map.end()
            }
            _ => Err(bad()),
        }
    }
}

pub(crate) fn chunk<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = input.split_first_chunk::<N>()?;
    *input = rest;
    Some(*head)
}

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
    form: TapeForm,
}

struct ArrayAccess<'de> {
    variant: &'static str,
    payload: &'de [u8],
    form: TapeForm,
}

impl<'a> TextTape<'a> {
    pub fn binary(bytes: &'a [u8]) -> Self {
        Self(bytes, TapeForm::Binary)
    }

    pub fn json(bytes: &'a [u8]) -> Self {
        Self(bytes, TapeForm::Json)
    }

    pub fn split(input: &mut &'a [u8]) -> Option<Self> {
        split_value(input).map(Self::binary)
    }

    pub fn record<T: Serialize + ?Sized>(
        value: &T,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        value.serialize(Recorder { output })
    }

    pub fn capture<'de, D: Deserializer<'de>>(
        deserializer: D,
        output: &mut Vec<u8>,
        then: impl FnOnce(TextTape<'_>) -> Result<(), de::value::Error>,
    ) -> Result<(), D::Error> {
        Capture {
            output,
            then: Some(then),
        }
        .deserialize(deserializer)
    }
}

impl<'de> TextTape<'de> {
    fn bare(self) -> Self {
        let mut bytes = self.0;
        while let Some((&SOME, rest)) = bytes.split_first() {
            bytes = rest;
        }
        Self(bytes, self.1)
    }

    fn token(self) -> Result<Token<'de>, ShapeError> {
        let (&tag, mut rest) = self.0.split_first().ok_or(ShapeError::Malformed)?;
        let input = &mut rest;
        let token = match tag {
            BOOL => Token::Bool(take(input, 1).ok_or(ShapeError::Malformed)? != [0]),
            I8 => Token::I8(i8::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            I16 => Token::I16(i16::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            I32 => Token::I32(i32::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            I64 => Token::I64(i64::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            U8 => Token::U8(u8::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            U16 => Token::U16(u16::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            U32 => Token::U32(u32::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            U64 => Token::U64(u64::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            F32 => Token::F32(f32::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            F64 => Token::F64(f64::from_le_bytes(
                chunk(input).ok_or(ShapeError::Malformed)?,
            )),
            STR => {
                let length = take_u32(input).ok_or(ShapeError::Malformed)?;
                let text = take(input, length).ok_or(ShapeError::Malformed)?;
                Token::Str(core::str::from_utf8(text).map_err(|_| ShapeError::Malformed)?)
            }
            BYTES => {
                let length = take_u32(input).ok_or(ShapeError::Malformed)?;
                Token::Bytes(take(input, length).ok_or(ShapeError::Malformed)?)
            }
            NONE => Token::None,
            SOME => Token::Some(rest),
            UNIT => Token::Unit,
            SEQ | MAP => {
                let length = take_u32(input).ok_or(ShapeError::Malformed)?;
                let remaining = take_u32(input).ok_or(ShapeError::Malformed)?;
                let body = take(input, length).ok_or(ShapeError::Malformed)?;
                let items = Items {
                    body,
                    remaining,
                    form: self.1,
                };
                if tag == SEQ {
                    Token::Seq(items)
                } else {
                    Token::Map(items)
                }
            }
            ARRAY => {
                let [index] = chunk(input).ok_or(ShapeError::Malformed)?;
                let variant = ARRAYS
                    .get(usize::from(index))
                    .ok_or(ShapeError::Malformed)?;
                Token::Array(ArrayAccess {
                    variant,
                    payload: rest,
                    form: self.1,
                })
            }
            _ => return Err(ShapeError::Malformed),
        };
        Ok(token)
    }
}

impl<'de> Deserializer<'de> for TextTape<'de> {
    type Error = de::value::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, de::value::Error> {
        match self.token().map_err(de::Error::custom)? {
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
            Token::Some(value) => TextTape(value, self.1).deserialize_any(visitor),
            Token::Unit => visitor.visit_unit(),
            Token::Seq(items) => visitor.visit_seq(items),
            Token::Map(items) => visitor.visit_map(items),
            Token::Array(array) => TextTape(array.payload, self.1).deserialize_any(visitor),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, de::value::Error> {
        match self.token().map_err(de::Error::custom)? {
            Token::None => visitor.visit_none(),
            Token::Some(value) => visitor.visit_some(TextTape(value, self.1)),
            Token::Unit if self.1 == TapeForm::Json => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, de::value::Error> {
        let bare = self.bare();
        match bare.token().map_err(de::Error::custom)? {
            Token::Array(array) if name == NBT_ARRAY_TAG => visitor.visit_enum(array),
            _ => visitor.visit_newtype_struct(bare),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, de::value::Error> {
        let bare = self.bare();
        match bare.token().map_err(de::Error::custom)? {
            Token::Str(variant) => visitor.visit_enum(BorrowedStrDeserializer::new(variant)),
            Token::Array(array) => visitor.visit_enum(array),
            _ => bare.deserialize_any(visitor),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, de::value::Error> {
        match self.token().map_err(de::Error::custom)? {
            Token::Bool(value) => visitor.visit_bool(value),
            _ if self.1 == TapeForm::Json => Err(malformed()),
            _ => self.deserialize_any(visitor),
        }
    }

    fn is_human_readable(&self) -> bool {
        self.1 == TapeForm::Json
    }

    forward_to_deserialize_any! {
        i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        unit unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}

impl<'de> de::SeqAccess<'de> for Items<'de> {
    type Error = de::value::Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, de::value::Error> {
        let Some(remaining) = self.remaining.checked_sub(1) else {
            return Ok(None);
        };
        self.remaining = remaining;
        let item = split_value(&mut self.body).ok_or_else(malformed)?;
        seed.deserialize(TextTape(item, self.form)).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.remaining)
    }
}

impl<'de> de::MapAccess<'de> for Items<'de> {
    type Error = de::value::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, de::value::Error> {
        de::SeqAccess::next_element_seed(self, seed)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, de::value::Error> {
        let value = split_value(&mut self.body).ok_or_else(malformed)?;
        seed.deserialize(TextTape(value, self.form))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.remaining)
    }
}

impl<'de> de::EnumAccess<'de> for ArrayAccess<'de> {
    type Error = de::value::Error;
    type Variant = TextTape<'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, TextTape<'de>), de::value::Error> {
        let variant = seed.deserialize(BorrowedStrDeserializer::new(self.variant))?;
        Ok((variant, TextTape(self.payload, self.form)))
    }
}

impl<'de> de::VariantAccess<'de> for TextTape<'de> {
    type Error = de::value::Error;

    fn unit_variant(self) -> Result<(), de::value::Error> {
        Err(malformed())
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(
        self,
        seed: T,
    ) -> Result<T::Value, de::value::Error> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        _visitor: V,
    ) -> Result<V::Value, de::value::Error> {
        Err(malformed())
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, de::value::Error> {
        Err(malformed())
    }
}

struct Capture<'o, F> {
    output: &'o mut Vec<u8>,
    then: Option<F>,
}

impl<F: FnOnce(TextTape<'_>) -> Result<(), de::value::Error>> Capture<'_, F> {
    fn record<E: de::Error>(
        self,
        write: impl FnOnce(Recorder<'_>) -> Result<(), ShapeError>,
    ) -> Result<(), E> {
        write(Recorder {
            output: &mut *self.output,
        })
        .map_err(E::custom)?;
        self.finish()
    }

    fn finish<E: de::Error>(self) -> Result<(), E> {
        match self.then {
            Some(then) => then(TextTape::json(self.output)).map_err(E::custom),
            None => Ok(()),
        }
    }
}

impl<'de, F: FnOnce(TextTape<'_>) -> Result<(), de::value::Error>> DeserializeSeed<'de>
    for Capture<'_, F>
{
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de, F: FnOnce(TextTape<'_>) -> Result<(), de::value::Error>> Visitor<'de> for Capture<'_, F> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a saved value")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<(), E> {
        self.record(|recorder| recorder.serialize_bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<(), E> {
        self.record(|recorder| recorder.serialize_i64(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<(), E> {
        self.record(|recorder| recorder.serialize_u64(value))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<(), E> {
        self.record(|recorder| recorder.serialize_f64(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<(), E> {
        self.record(|recorder| recorder.serialize_str(value))
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        self.record(|recorder| recorder.serialize_unit())
    }

    fn visit_none<E: de::Error>(self) -> Result<(), E> {
        self.record(|recorder| recorder.serialize_none())
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        self.output.push(SOME);
        deserializer.deserialize_any(self)
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let mut open = Recorder {
            output: &mut *self.output,
        }
        .open(SEQ);
        while seq
            .next_element_seed(Capture {
                output: open.output,
                then: None::<F>,
            })?
            .is_some()
        {
            open.count = open
                .count
                .checked_add(1)
                .ok_or_else(|| de::Error::custom(BAD_TAPE))?;
        }
        open.close().map_err(de::Error::custom)?;
        self.finish()
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut open = Recorder {
            output: &mut *self.output,
        }
        .open(MAP);
        while map
            .next_key_seed(Capture {
                output: open.output,
                then: None::<F>,
            })?
            .is_some()
        {
            map.next_value_seed(Capture {
                output: open.output,
                then: None::<F>,
            })?;
            open.count = open
                .count
                .checked_add(1)
                .ok_or_else(|| de::Error::custom(BAD_TAPE))?;
        }
        open.keep_last_keys().map_err(de::Error::custom)?;
        open.close().map_err(de::Error::custom)?;
        self.finish()
    }
}

pub(crate) fn read_var_int(
    input: &mut &[u8],
    bad: impl FnOnce() -> ShapeError,
) -> Result<i32, ShapeError> {
    VarInt::decode(input)
        .map(|VarInt(value)| value)
        .map_err(|error| match error.kind() {
            ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
            _ => bad(),
        })
}

pub(crate) fn read_byte(input: &mut &[u8]) -> Result<u8, ShapeError> {
    let (byte, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
    *input = rest;
    Ok(*byte)
}

pub(crate) fn read_array<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], ShapeError> {
    let (bytes, rest) = input
        .split_first_chunk::<N>()
        .ok_or(ShapeError::UnexpectedEnd)?;
    *input = rest;
    Ok(*bytes)
}

pub(crate) fn read_bytes<'a>(input: &mut &'a [u8], count: usize) -> Result<&'a [u8], ShapeError> {
    let (bytes, rest) = input
        .split_at_checked(count)
        .ok_or(ShapeError::UnexpectedEnd)?;
    *input = rest;
    Ok(bytes)
}
