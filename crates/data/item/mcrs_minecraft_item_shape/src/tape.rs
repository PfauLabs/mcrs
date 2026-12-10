use alloc::vec::Vec;
use core::fmt;
use core::fmt::Display;

use mcrs_minecraft_nbt::NBT_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_BYTE_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_INT_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_LONG_ARRAY_TAG;
use serde::Serialize;
use serde::Serializer;
use serde::de;
use serde::ser;
use serde::ser::Impossible;
use serde::ser::SerializeMap;
use serde::ser::SerializeSeq;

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

#[derive(Clone, Copy, Debug)]
pub(crate) struct TapeFault;

impl Display for TapeFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the value has no tape form")
    }
}

impl core::error::Error for TapeFault {}

impl ser::Error for TapeFault {
    fn custom<T: Display>(_message: T) -> Self {
        Self
    }
}

impl de::Error for TapeFault {
    fn custom<T: Display>(_message: T) -> Self {
        Self
    }
}

pub(crate) fn record<T: Serialize + ?Sized>(
    value: &T,
    output: &mut Vec<u8>,
) -> Result<(), TapeFault> {
    value.serialize(Recorder { output })
}

struct Recorder<'o> {
    output: &'o mut Vec<u8>,
}

impl<'o> Recorder<'o> {
    fn token(self, tag: u8, bytes: &[u8]) -> Result<(), TapeFault> {
        self.output.push(tag);
        self.output.extend_from_slice(bytes);
        Ok(())
    }

    fn length(self, tag: u8, bytes: &[u8]) -> Result<(), TapeFault> {
        let length = u32::try_from(bytes.len()).map_err(|_| TapeFault)?;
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

impl Open<'_> {
    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), TapeFault> {
        value.serialize(Recorder {
            output: self.output,
        })
    }

    fn close(self) -> Result<(), TapeFault> {
        let end = self.start.checked_add(HEAD).ok_or(TapeFault)?;
        let body = self.output.len().checked_sub(end).ok_or(TapeFault)?;
        let body = u32::try_from(body).map_err(|_| TapeFault)?;
        let head = self.output.get_mut(self.start..end).ok_or(TapeFault)?;
        let (length, count) = head.split_at_mut(U32_BYTES);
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
    type Error = TapeFault;
    type SerializeSeq = Open<'o>;
    type SerializeTuple = Open<'o>;
    type SerializeTupleStruct = Open<'o>;
    type SerializeTupleVariant = Impossible<(), TapeFault>;
    type SerializeMap = Open<'o>;
    type SerializeStruct = Open<'o>;
    type SerializeStructVariant = Impossible<(), TapeFault>;

    fn is_human_readable(&self) -> bool {
        false
    }

    fn serialize_bool(self, value: bool) -> Result<(), TapeFault> {
        self.token(BOOL, &[u8::from(value)])
    }

    fn serialize_i8(self, value: i8) -> Result<(), TapeFault> {
        self.token(I8, &value.to_le_bytes())
    }

    fn serialize_i16(self, value: i16) -> Result<(), TapeFault> {
        self.token(I16, &value.to_le_bytes())
    }

    fn serialize_i32(self, value: i32) -> Result<(), TapeFault> {
        self.token(I32, &value.to_le_bytes())
    }

    fn serialize_i64(self, value: i64) -> Result<(), TapeFault> {
        self.token(I64, &value.to_le_bytes())
    }

    fn serialize_u8(self, value: u8) -> Result<(), TapeFault> {
        self.token(U8, &value.to_le_bytes())
    }

    fn serialize_u16(self, value: u16) -> Result<(), TapeFault> {
        self.token(U16, &value.to_le_bytes())
    }

    fn serialize_u32(self, value: u32) -> Result<(), TapeFault> {
        self.token(U32, &value.to_le_bytes())
    }

    fn serialize_u64(self, value: u64) -> Result<(), TapeFault> {
        self.token(U64, &value.to_le_bytes())
    }

    fn serialize_f32(self, value: f32) -> Result<(), TapeFault> {
        self.token(F32, &value.to_le_bytes())
    }

    fn serialize_f64(self, value: f64) -> Result<(), TapeFault> {
        self.token(F64, &value.to_le_bytes())
    }

    fn serialize_char(self, value: char) -> Result<(), TapeFault> {
        let mut buffer = [0; 4];
        self.serialize_str(value.encode_utf8(&mut buffer))
    }

    fn serialize_str(self, value: &str) -> Result<(), TapeFault> {
        self.length(STR, value.as_bytes())
    }

    fn collect_str<T: Display + ?Sized>(self, value: &T) -> Result<(), TapeFault> {
        self.output.push(STR);
        let start = self.output.len();
        self.output.extend_from_slice(&[0; U32_BYTES]);
        fmt::write(
            &mut StrWriter {
                output: self.output,
            },
            format_args!("{value}"),
        )
        .map_err(|_| TapeFault)?;
        let end = start.checked_add(U32_BYTES).ok_or(TapeFault)?;
        let length = self.output.len().checked_sub(end).ok_or(TapeFault)?;
        let length = u32::try_from(length).map_err(|_| TapeFault)?;
        self.output
            .get_mut(start..end)
            .ok_or(TapeFault)?
            .copy_from_slice(&length.to_le_bytes());
        Ok(())
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<(), TapeFault> {
        self.length(BYTES, value)
    }

    fn serialize_none(self) -> Result<(), TapeFault> {
        self.token(NONE, &[])
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), TapeFault> {
        self.output.push(SOME);
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), TapeFault> {
        self.token(UNIT, &[])
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), TapeFault> {
        self.serialize_unit()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<(), TapeFault> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), TapeFault> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), TapeFault> {
        if name != NBT_ARRAY_TAG {
            return Err(TapeFault);
        }
        let index = ARRAYS
            .iter()
            .position(|known| *known == variant)
            .and_then(|index| u8::try_from(index).ok())
            .ok_or(TapeFault)?;
        self.output.push(ARRAY);
        self.output.push(index);
        value.serialize(self)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Open<'o>, TapeFault> {
        Ok(self.open(SEQ))
    }

    fn serialize_tuple(self, _len: usize) -> Result<Open<'o>, TapeFault> {
        Ok(self.open(SEQ))
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Open<'o>, TapeFault> {
        Ok(self.open(SEQ))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, TapeFault> {
        Err(TapeFault)
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Open<'o>, TapeFault> {
        Ok(self.open(MAP))
    }

    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Open<'o>, TapeFault> {
        Ok(self.open(MAP))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, TapeFault> {
        Err(TapeFault)
    }
}

impl SerializeSeq for Open<'_> {
    type Ok = ();
    type Error = TapeFault;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), TapeFault> {
        self.count = self.count.checked_add(1).ok_or(TapeFault)?;
        self.item(value)
    }

    fn end(self) -> Result<(), TapeFault> {
        self.close()
    }
}

impl ser::SerializeTuple for Open<'_> {
    type Ok = ();
    type Error = TapeFault;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), TapeFault> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), TapeFault> {
        self.close()
    }
}

impl ser::SerializeTupleStruct for Open<'_> {
    type Ok = ();
    type Error = TapeFault;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), TapeFault> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), TapeFault> {
        self.close()
    }
}

impl SerializeMap for Open<'_> {
    type Ok = ();
    type Error = TapeFault;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), TapeFault> {
        self.count = self.count.checked_add(1).ok_or(TapeFault)?;
        self.item(key)
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), TapeFault> {
        self.item(value)
    }

    fn end(self) -> Result<(), TapeFault> {
        self.close()
    }
}

impl ser::SerializeStruct for Open<'_> {
    type Ok = ();
    type Error = TapeFault;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), TapeFault> {
        SerializeMap::serialize_entry(self, key, value)
    }

    fn end(self) -> Result<(), TapeFault> {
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

pub(crate) fn split<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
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
            split(&mut rest)?;
            0
        }
        ARRAY => {
            take(&mut rest, 1)?;
            split(&mut rest)?;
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

pub(crate) struct Tape<'a>(pub(crate) &'a [u8]);

impl Serialize for Tape<'_> {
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
            SOME => serializer.serialize_some(&Tape(input)),
            ARRAY => {
                let [index] = chunk(input).ok_or_else(bad)?;
                let variant = ARRAYS.get(usize::from(index)).ok_or_else(bad)?;
                serializer.serialize_newtype_variant(
                    NBT_ARRAY_TAG,
                    u32::from(index),
                    variant,
                    &Tape(input),
                )
            }
            SEQ => {
                let length = take_u32(input).ok_or_else(bad)?;
                let count = take_u32(input).ok_or_else(bad)?;
                let mut body = take(input, length).ok_or_else(bad)?;
                let mut seq = serializer.serialize_seq(Some(count))?;
                for _ in 0..count {
                    seq.serialize_element(&Tape(split(&mut body).ok_or_else(bad)?))?;
                }
                seq.end()
            }
            MAP => {
                let length = take_u32(input).ok_or_else(bad)?;
                let count = take_u32(input).ok_or_else(bad)?;
                let mut body = take(input, length).ok_or_else(bad)?;
                let mut map = serializer.serialize_map(Some(count))?;
                for _ in 0..count {
                    let key = split(&mut body).ok_or_else(bad)?;
                    let value = split(&mut body).ok_or_else(bad)?;
                    map.serialize_entry(&Tape(key), &Tape(value))?;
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
