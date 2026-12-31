use mcrs_minecraft_nbt::BYTE_ID;
use mcrs_minecraft_nbt::COMPOUND_ID;
use mcrs_minecraft_nbt::DOUBLE_ID;
use mcrs_minecraft_nbt::END_ID;
use mcrs_minecraft_nbt::FLOAT_ID;
use mcrs_minecraft_nbt::INT_ID;
use mcrs_minecraft_nbt::LIST_ID;
use mcrs_minecraft_nbt::LONG_ID;
use mcrs_minecraft_nbt::SHORT_ID;
use mcrs_minecraft_nbt::STRING_ID;
use mcrs_minecraft_wire::Sink;
use serde::Serialize;
use serde::Serializer;
use serde::ser;
use serde::ser::Impossible;

use crate::array_writer::ArrayWriter;
use crate::array_writer::array_kind;
use crate::array_writer::length;
use crate::array_writer::patch;
use crate::array_writer::write_byte_array;
use crate::error::WireBytesError;
use crate::key_writer::KeyWriter;
use crate::key_writer::write_string;

pub fn encode_wire_bytes<T: Serialize + ?Sized>(
    value: &T,
    output: &mut Vec<u8>,
) -> Result<(), WireBytesError> {
    let start = output.len();
    let written = write_root(value, output, start);
    if written.is_err() {
        output.truncate(start);
    }
    written
}

fn write_root<T: Serialize + ?Sized>(
    value: &T,
    output: &mut Vec<u8>,
    start: usize,
) -> Result<(), WireBytesError> {
    output.push(END_ID);
    let id = value
        .serialize(PayloadWriter {
            output: &mut *output,
        })?
        .id()
        .ok_or(WireBytesError::EndRoot)?;
    patch(output, start, &[id])
}

#[derive(Clone, Copy)]
enum Written {
    End,
    Tag(u8),
    Wrapper,
}

impl Written {
    fn id(self) -> Option<u8> {
        match self {
            Self::End => None,
            Self::Tag(id) => Some(id),
            Self::Wrapper => Some(COMPOUND_ID),
        }
    }
}

struct PayloadWriter<'o> {
    output: &'o mut Vec<u8>,
}

impl PayloadWriter<'_> {
    fn put(self, id: u8, bytes: &[u8]) -> Result<Written, WireBytesError> {
        self.output.extend_from_slice(bytes);
        Ok(Written::Tag(id))
    }
}

impl<'o> Serializer for PayloadWriter<'o> {
    type Ok = Written;
    type Error = WireBytesError;
    type SerializeSeq = ListWriter<'o>;
    type SerializeTuple = ListWriter<'o>;
    type SerializeTupleStruct = ListWriter<'o>;
    type SerializeTupleVariant = Impossible<Written, WireBytesError>;
    type SerializeMap = CompoundWriter<'o>;
    type SerializeStruct = CompoundWriter<'o>;
    type SerializeStructVariant = Impossible<Written, WireBytesError>;

    fn is_human_readable(&self) -> bool {
        false
    }

    fn serialize_bool(self, value: bool) -> Result<Written, WireBytesError> {
        self.put(BYTE_ID, &[u8::from(value)])
    }

    fn serialize_i8(self, value: i8) -> Result<Written, WireBytesError> {
        self.put(BYTE_ID, &value.to_be_bytes())
    }

    fn serialize_i16(self, value: i16) -> Result<Written, WireBytesError> {
        self.put(SHORT_ID, &value.to_be_bytes())
    }

    fn serialize_i32(self, value: i32) -> Result<Written, WireBytesError> {
        self.put(INT_ID, &value.to_be_bytes())
    }

    fn serialize_i64(self, value: i64) -> Result<Written, WireBytesError> {
        self.put(LONG_ID, &value.to_be_bytes())
    }

    fn serialize_u8(self, value: u8) -> Result<Written, WireBytesError> {
        self.put(BYTE_ID, &value.to_be_bytes())
    }

    fn serialize_u16(self, value: u16) -> Result<Written, WireBytesError> {
        self.put(SHORT_ID, &value.to_be_bytes())
    }

    fn serialize_u32(self, value: u32) -> Result<Written, WireBytesError> {
        self.put(INT_ID, &value.to_be_bytes())
    }

    fn serialize_u64(self, value: u64) -> Result<Written, WireBytesError> {
        self.put(LONG_ID, &value.to_be_bytes())
    }

    fn serialize_f32(self, value: f32) -> Result<Written, WireBytesError> {
        self.put(FLOAT_ID, &(value + 0.0).to_be_bytes())
    }

    fn serialize_f64(self, value: f64) -> Result<Written, WireBytesError> {
        self.put(DOUBLE_ID, &(value + 0.0).to_be_bytes())
    }

    fn serialize_char(self, _value: char) -> Result<Written, WireBytesError> {
        Err(WireBytesError::Unsupported)
    }

    fn serialize_str(self, value: &str) -> Result<Written, WireBytesError> {
        write_string(self.output, value)?;
        Ok(Written::Tag(STRING_ID))
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<Written, WireBytesError> {
        write_byte_array(self.output, value).map(Written::Tag)
    }

    fn serialize_none(self) -> Result<Written, WireBytesError> {
        Ok(Written::End)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Written, WireBytesError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<Written, WireBytesError> {
        Ok(Written::End)
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<Written, WireBytesError> {
        Ok(Written::End)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<Written, WireBytesError> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<Written, WireBytesError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Written, WireBytesError> {
        let kind = array_kind(name, variant)?;
        value
            .serialize(ArrayWriter {
                output: self.output,
                kind,
            })
            .map(Written::Tag)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<ListWriter<'o>, WireBytesError> {
        Ok(ListWriter::open(self.output))
    }

    fn serialize_tuple(self, _len: usize) -> Result<ListWriter<'o>, WireBytesError> {
        Ok(ListWriter::open(self.output))
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<ListWriter<'o>, WireBytesError> {
        Ok(ListWriter::open(self.output))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, WireBytesError> {
        Err(WireBytesError::Unsupported)
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<CompoundWriter<'o>, WireBytesError> {
        Ok(CompoundWriter::open(self.output))
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<CompoundWriter<'o>, WireBytesError> {
        Ok(CompoundWriter::open(self.output))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, WireBytesError> {
        Err(WireBytesError::Unsupported)
    }
}

const WRAPPER_FLAG: u8 = 0x80;
const PREFIX: usize = 5;
const WRAP_HEAD: usize = 3;

#[derive(Clone, Copy)]
enum Elements {
    None,
    Same(u8),
    Mixed,
}

impl Elements {
    fn with(self, id: u8) -> Self {
        match self {
            Self::None => Self::Same(id),
            Self::Same(known) if known == id => self,
            Self::Same(_) | Self::Mixed => Self::Mixed,
        }
    }

    fn id(self) -> u8 {
        match self {
            Self::None => END_ID,
            Self::Same(id) => id,
            Self::Mixed => COMPOUND_ID,
        }
    }
}

struct ListWriter<'o> {
    output: &'o mut Vec<u8>,
    header: usize,
    elements: Elements,
    count: usize,
}

impl<'o> ListWriter<'o> {
    fn open(output: &'o mut Vec<u8>) -> Self {
        let header = output.len();
        output.extend_from_slice(&[END_ID; PREFIX]);
        Self {
            output,
            header,
            elements: Elements::None,
            count: 0,
        }
    }

    fn element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WireBytesError> {
        let start = self.output.len();
        self.output.extend_from_slice(&[END_ID; PREFIX]);
        let written = value.serialize(PayloadWriter {
            output: &mut *self.output,
        })?;
        let id = written.id().ok_or(WireBytesError::EndInList)?;
        let flag = match written {
            Written::Wrapper => id | WRAPPER_FLAG,
            Written::End | Written::Tag(_) => id,
        };
        let body = start
            .checked_add(PREFIX)
            .and_then(|body| self.output.len().checked_sub(body))
            .ok_or(WireBytesError::TooLong)?;
        let body = u32::try_from(body).map_err(|_| WireBytesError::TooLong)?;
        let [first, second, third, fourth] = body.to_be_bytes();
        patch(self.output, start, &[flag, first, second, third, fourth])?;
        self.elements = self.elements.with(id);
        self.count = self.count.checked_add(1).ok_or(WireBytesError::TooLong)?;
        Ok(())
    }

    fn close(self) -> Result<Written, WireBytesError> {
        let list = self.elements.id();
        let body = self
            .header
            .checked_add(PREFIX)
            .ok_or(WireBytesError::TooLong)?;
        let end = compact(self.output, body, list)?;
        self.output.truncate(end);
        patch(self.output, self.header, &[list])?;
        let count = self.header.checked_add(1).ok_or(WireBytesError::TooLong)?;
        patch(self.output, count, &length(self.count)?)?;
        Ok(Written::Tag(LIST_ID))
    }
}

fn compact(output: &mut [u8], mut read: usize, list: u8) -> Result<usize, WireBytesError> {
    let malformed = WireBytesError::TooLong;
    let mut write = read;
    while read < output.len() {
        let (&flag, rest) = output
            .get(read..)
            .and_then(<[u8]>::split_first)
            .ok_or(malformed)?;
        let body = rest.first_chunk::<4>().ok_or(malformed)?;
        let body = usize::try_from(u32::from_be_bytes(*body)).map_err(|_| malformed)?;
        let id = flag & !WRAPPER_FLAG;
        let wrapped = list == COMPOUND_ID && (id != COMPOUND_ID || flag != id);
        if wrapped {
            patch(output, write, &[id, 0, 0])?;
            write = write.checked_add(WRAP_HEAD).ok_or(malformed)?;
        }
        let source = read.checked_add(PREFIX).ok_or(malformed)?;
        let source_end = source.checked_add(body).ok_or(malformed)?;
        let write_end = write.checked_add(body).ok_or(malformed)?;
        if source_end > output.len() || write_end > source_end {
            return Err(malformed);
        }
        output.copy_within(source..source_end, write);
        write = write_end;
        if wrapped {
            patch(output, write, &[END_ID])?;
            write = write.checked_add(1).ok_or(malformed)?;
        }
        read = source_end;
    }
    Ok(write)
}

impl ser::SerializeSeq for ListWriter<'_> {
    type Ok = Written;
    type Error = WireBytesError;

    fn serialize_element<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), WireBytesError> {
        self.element(value)
    }

    fn end(self) -> Result<Written, WireBytesError> {
        self.close()
    }
}

impl ser::SerializeTuple for ListWriter<'_> {
    type Ok = Written;
    type Error = WireBytesError;

    fn serialize_element<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), WireBytesError> {
        self.element(value)
    }

    fn end(self) -> Result<Written, WireBytesError> {
        self.close()
    }
}

impl ser::SerializeTupleStruct for ListWriter<'_> {
    type Ok = Written;
    type Error = WireBytesError;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WireBytesError> {
        self.element(value)
    }

    fn end(self) -> Result<Written, WireBytesError> {
        self.close()
    }
}

const EMPTY_KEY: usize = 3;

#[derive(Clone, Copy)]
enum Entries {
    None,
    Wrapper,
    Plain,
}

struct CompoundWriter<'o> {
    output: &'o mut Vec<u8>,
    entry: usize,
    entries: Entries,
}

impl<'o> CompoundWriter<'o> {
    fn open(output: &'o mut Vec<u8>) -> Self {
        let entry = output.len();
        Self {
            output,
            entry,
            entries: Entries::None,
        }
    }

    fn key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), WireBytesError> {
        self.entry = self.output.len();
        self.output.push(END_ID);
        key.serialize(KeyWriter {
            output: &mut *self.output,
        })
    }

    fn value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WireBytesError> {
        let key_length = self.output.len().checked_sub(self.entry);
        let written = value.serialize(PayloadWriter {
            output: &mut *self.output,
        })?;
        let Some(id) = written.id() else {
            self.output.truncate(self.entry);
            return Ok(());
        };
        patch(self.output, self.entry, &[id])?;
        self.entries = match self.entries {
            Entries::None if key_length == Some(EMPTY_KEY) => Entries::Wrapper,
            Entries::None | Entries::Wrapper | Entries::Plain => Entries::Plain,
        };
        Ok(())
    }

    fn close(self) -> Written {
        self.output.push(END_ID);
        match self.entries {
            Entries::Wrapper => Written::Wrapper,
            Entries::None | Entries::Plain => Written::Tag(COMPOUND_ID),
        }
    }
}

impl ser::SerializeMap for CompoundWriter<'_> {
    type Ok = Written;
    type Error = WireBytesError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), WireBytesError> {
        self.key(key)
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WireBytesError> {
        self.value(value)
    }

    fn end(self) -> Result<Written, WireBytesError> {
        Ok(self.close())
    }
}

impl ser::SerializeStruct for CompoundWriter<'_> {
    type Ok = Written;
    type Error = WireBytesError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), WireBytesError> {
        self.key(key)?;
        self.value(value)
    }

    fn end(self) -> Result<Written, WireBytesError> {
        Ok(self.close())
    }
}

pub fn encode_wire<T: Serialize>(
    value: &T,
    out: &mut impl Sink,
) -> mcrs_minecraft_wire::Result<()> {
    let mut bytes = Vec::new();
    encode_wire_bytes(value, &mut bytes)?;
    out.put(&bytes);
    Ok(())
}
