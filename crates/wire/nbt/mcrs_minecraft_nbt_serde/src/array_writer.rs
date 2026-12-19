use mcrs_minecraft_nbt::BYTE_ARRAY_ID;
use mcrs_minecraft_nbt::INT_ARRAY_ID;
use mcrs_minecraft_nbt::LONG_ARRAY_ID;
use mcrs_minecraft_nbt::NBT_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_BYTE_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_INT_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_LONG_ARRAY_TAG;
use serde::Serialize;
use serde::Serializer;
use serde::ser;
use serde::ser::Impossible;

use crate::nbt_array::ArrayKind;
use crate::wire_bytes_error::WireBytesError;

pub(crate) fn patch(output: &mut [u8], at: usize, bytes: &[u8]) -> Result<(), WireBytesError> {
    let end = at.checked_add(bytes.len()).ok_or(WireBytesError::TooLong)?;
    output
        .get_mut(at..end)
        .ok_or(WireBytesError::TooLong)?
        .copy_from_slice(bytes);
    Ok(())
}

pub(crate) fn length(length: usize) -> Result<[u8; 4], WireBytesError> {
    i32::try_from(length)
        .map(i32::to_be_bytes)
        .map_err(|_| WireBytesError::TooLong)
}

pub(crate) fn write_byte_array(output: &mut Vec<u8>, bytes: &[u8]) -> Result<u8, WireBytesError> {
    output.extend_from_slice(&length(bytes.len())?);
    output.extend_from_slice(bytes);
    Ok(BYTE_ARRAY_ID)
}

pub(crate) fn array_kind(name: &str, variant: &str) -> Result<ArrayKind, WireBytesError> {
    match (name, variant) {
        (NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG) => Ok(ArrayKind::Byte),
        (NBT_ARRAY_TAG, NBT_INT_ARRAY_TAG) => Ok(ArrayKind::Int),
        (NBT_ARRAY_TAG, NBT_LONG_ARRAY_TAG) => Ok(ArrayKind::Long),
        _ => Err(WireBytesError::Unsupported),
    }
}

fn array_id(kind: ArrayKind) -> u8 {
    match kind {
        ArrayKind::Byte => BYTE_ARRAY_ID,
        ArrayKind::Int => INT_ARRAY_ID,
        ArrayKind::Long => LONG_ARRAY_ID,
    }
}

fn refused<T>() -> Result<T, WireBytesError> {
    Err(WireBytesError::ArrayElement)
}

pub(crate) struct ArrayWriter<'o> {
    pub(crate) output: &'o mut Vec<u8>,
    pub(crate) kind: ArrayKind,
}

impl<'o> ArrayWriter<'o> {
    fn open(self) -> ArrayItems<'o> {
        let header = self.output.len();
        self.output.extend_from_slice(&[0; 4]);
        ArrayItems {
            output: self.output,
            kind: self.kind,
            header,
            count: 0,
        }
    }
}

impl<'o> Serializer for ArrayWriter<'o> {
    type Ok = u8;
    type Error = WireBytesError;
    type SerializeSeq = ArrayItems<'o>;
    type SerializeTuple = ArrayItems<'o>;
    type SerializeTupleStruct = ArrayItems<'o>;
    type SerializeTupleVariant = Impossible<u8, WireBytesError>;
    type SerializeMap = Impossible<u8, WireBytesError>;
    type SerializeStruct = Impossible<u8, WireBytesError>;
    type SerializeStructVariant = Impossible<u8, WireBytesError>;

    fn is_human_readable(&self) -> bool {
        false
    }

    fn serialize_bool(self, _value: bool) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_i8(self, _value: i8) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_i16(self, _value: i16) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_i32(self, _value: i32) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_i64(self, _value: i64) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_u8(self, _value: u8) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_u16(self, _value: u16) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_u32(self, _value: u32) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_u64(self, _value: u64) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_f32(self, _value: f32) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_f64(self, _value: f64) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_char(self, _value: char) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_str(self, _value: &str) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<u8, WireBytesError> {
        write_byte_array(self.output, value)
    }

    fn serialize_none(self) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<u8, WireBytesError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
    ) -> Result<u8, WireBytesError> {
        refused()
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<u8, WireBytesError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<u8, WireBytesError> {
        let kind = array_kind(name, variant).map_err(|_| WireBytesError::ArrayElement)?;
        value.serialize(ArrayWriter {
            output: self.output,
            kind,
        })
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<ArrayItems<'o>, WireBytesError> {
        Ok(self.open())
    }

    fn serialize_tuple(self, _len: usize) -> Result<ArrayItems<'o>, WireBytesError> {
        Ok(self.open())
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<ArrayItems<'o>, WireBytesError> {
        Ok(self.open())
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, WireBytesError> {
        refused()
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, WireBytesError> {
        refused()
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, WireBytesError> {
        refused()
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, WireBytesError> {
        refused()
    }
}

pub(crate) struct ArrayItems<'o> {
    output: &'o mut Vec<u8>,
    kind: ArrayKind,
    header: usize,
    count: usize,
}

impl ArrayItems<'_> {
    fn element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WireBytesError> {
        value.serialize(ElementWriter {
            output: &mut *self.output,
            kind: self.kind,
        })?;
        self.count = self.count.checked_add(1).ok_or(WireBytesError::TooLong)?;
        Ok(())
    }

    fn close(self) -> Result<u8, WireBytesError> {
        patch(self.output, self.header, &length(self.count)?)?;
        Ok(array_id(self.kind))
    }
}

impl ser::SerializeSeq for ArrayItems<'_> {
    type Ok = u8;
    type Error = WireBytesError;

    fn serialize_element<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), WireBytesError> {
        self.element(value)
    }

    fn end(self) -> Result<u8, WireBytesError> {
        self.close()
    }
}

impl ser::SerializeTuple for ArrayItems<'_> {
    type Ok = u8;
    type Error = WireBytesError;

    fn serialize_element<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), WireBytesError> {
        self.element(value)
    }

    fn end(self) -> Result<u8, WireBytesError> {
        self.close()
    }
}

impl ser::SerializeTupleStruct for ArrayItems<'_> {
    type Ok = u8;
    type Error = WireBytesError;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WireBytesError> {
        self.element(value)
    }

    fn end(self) -> Result<u8, WireBytesError> {
        self.close()
    }
}

struct ElementWriter<'o> {
    output: &'o mut Vec<u8>,
    kind: ArrayKind,
}

impl ElementWriter<'_> {
    fn put(self, kind: ArrayKind, bytes: &[u8]) -> Result<(), WireBytesError> {
        if kind != self.kind {
            return refused();
        }
        self.output.extend_from_slice(bytes);
        Ok(())
    }
}

impl Serializer for ElementWriter<'_> {
    type Ok = ();
    type Error = WireBytesError;
    type SerializeSeq = Impossible<(), WireBytesError>;
    type SerializeTuple = Impossible<(), WireBytesError>;
    type SerializeTupleStruct = Impossible<(), WireBytesError>;
    type SerializeTupleVariant = Impossible<(), WireBytesError>;
    type SerializeMap = Impossible<(), WireBytesError>;
    type SerializeStruct = Impossible<(), WireBytesError>;
    type SerializeStructVariant = Impossible<(), WireBytesError>;

    fn is_human_readable(&self) -> bool {
        false
    }

    fn serialize_bool(self, value: bool) -> Result<(), WireBytesError> {
        self.put(ArrayKind::Byte, &[u8::from(value)])
    }

    fn serialize_i8(self, value: i8) -> Result<(), WireBytesError> {
        self.put(ArrayKind::Byte, &value.to_be_bytes())
    }

    fn serialize_i16(self, _value: i16) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_i32(self, value: i32) -> Result<(), WireBytesError> {
        self.put(ArrayKind::Int, &value.to_be_bytes())
    }

    fn serialize_i64(self, value: i64) -> Result<(), WireBytesError> {
        self.put(ArrayKind::Long, &value.to_be_bytes())
    }

    fn serialize_u8(self, value: u8) -> Result<(), WireBytesError> {
        self.put(ArrayKind::Byte, &value.to_be_bytes())
    }

    fn serialize_u16(self, _value: u16) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_u32(self, value: u32) -> Result<(), WireBytesError> {
        self.put(ArrayKind::Int, &value.to_be_bytes())
    }

    fn serialize_u64(self, value: u64) -> Result<(), WireBytesError> {
        self.put(ArrayKind::Long, &value.to_be_bytes())
    }

    fn serialize_f32(self, _value: f32) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_f64(self, _value: f64) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_char(self, _value: char) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_str(self, _value: &str) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_bytes(self, _value: &[u8]) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_none(self) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), WireBytesError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
    ) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), WireBytesError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<(), WireBytesError> {
        refused()
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, WireBytesError> {
        refused()
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, WireBytesError> {
        refused()
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, WireBytesError> {
        refused()
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, WireBytesError> {
        refused()
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, WireBytesError> {
        refused()
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, WireBytesError> {
        refused()
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, WireBytesError> {
        refused()
    }
}
