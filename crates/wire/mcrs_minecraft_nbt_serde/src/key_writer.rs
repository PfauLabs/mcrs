use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;
use serde::Serialize;
use serde::Serializer;
use serde::ser::Impossible;

use crate::wire_bytes_error::WireBytesError;

pub(crate) fn write_string(output: &mut Vec<u8>, text: &str) -> Result<(), WireBytesError> {
    WriteAdaptor::new(output)
        .write_string(text)
        .map_err(|_| WireBytesError::TooLong)
}

pub(crate) struct KeyWriter<'o> {
    pub(crate) output: &'o mut Vec<u8>,
}

fn not_a_string<T>() -> Result<T, WireBytesError> {
    Err(WireBytesError::KeyNotString)
}

impl Serializer for KeyWriter<'_> {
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

    fn serialize_bool(self, _value: bool) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_i8(self, _value: i8) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_i16(self, _value: i16) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_i32(self, _value: i32) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_i64(self, _value: i64) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_u8(self, _value: u8) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_u16(self, _value: u16) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_u32(self, _value: u32) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_u64(self, _value: u64) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_f32(self, _value: f32) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_f64(self, _value: f64) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_char(self, _value: char) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_str(self, value: &str) -> Result<(), WireBytesError> {
        write_string(self.output, value)
    }

    fn serialize_bytes(self, _value: &[u8]) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_none(self) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), WireBytesError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), WireBytesError> {
        not_a_string()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<(), WireBytesError> {
        self.serialize_str(variant)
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
        not_a_string()
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, WireBytesError> {
        not_a_string()
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, WireBytesError> {
        not_a_string()
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, WireBytesError> {
        not_a_string()
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, WireBytesError> {
        not_a_string()
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, WireBytesError> {
        not_a_string()
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, WireBytesError> {
        not_a_string()
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, WireBytesError> {
        not_a_string()
    }
}
