use core::fmt::{self, Write as _};
use core::iter;

use serde::ser::{self, Impossible, Serialize, Serializer};

use mcrs_minecraft_nbt::END_ID;

use crate::ArrayKind;
use crate::exact_writer::Head;
use crate::probe::{
    Fail, Fast, OPTIONAL, REFUSED, SHORT_TEXT, answer, array_kind, fail, kind_of, open,
    pass_through, refuse_containers, refuse_variants,
};

const LIST_HEAD: usize = 5;
const LENGTH: usize = 4;
const ABSENT: usize = 0;

#[inline(always)]
pub(crate) fn size_of_root<T: Serialize + ?Sized>(value: &T, head: Head) -> Fast<usize> {
    Ok(value.serialize(Size)? + head.len() as usize)
}

#[inline(always)]
fn text_size(text: &str) -> usize {
    if text.len() > SHORT_TEXT {
        long_text_size(text.as_bytes())
    } else {
        2 + text.len() + text.len() / 2
    }
}

#[inline(never)]
fn long_text_size(text: &[u8]) -> usize {
    text.iter().fold(2 + text.len(), |size, &byte| {
        size + usize::from(byte == 0) + 2 * usize::from(byte >= 0xF0)
    })
}

struct ShownSize(usize);

impl fmt::Write for ShownSize {
    #[inline]
    fn write_str(&mut self, part: &str) -> fmt::Result {
        self.0 += text_size(part);
        Ok(())
    }
}

struct Size;

impl Serializer for Size {
    type Ok = usize;
    type Error = Fail;
    type SerializeSeq = ListSize;
    type SerializeTuple = ListSize;
    type SerializeTupleStruct = ListSize;
    type SerializeTupleVariant = Impossible<usize, Fail>;
    type SerializeMap = CompoundSize;
    type SerializeStruct = CompoundSize;
    type SerializeStructVariant = Impossible<usize, Fail>;

    answer! { Fail;
        serialize_bool(bool) = Ok(1);
        serialize_i8(i8) = Ok(1);
        serialize_u8(u8) = Ok(1);
        serialize_i16(i16) = Ok(2);
        serialize_u16(u16) = Ok(2);
        serialize_i32(i32) = Ok(4);
        serialize_u32(u32) = Ok(4);
        serialize_i64(i64) = Ok(8);
        serialize_u64(u64) = Ok(8);
        serialize_f32(f32) = Ok(4);
        serialize_f64(f64) = Ok(8);
        serialize_char(char) = fail();
        serialize_none() = Ok(ABSENT);
        serialize_unit() = Ok(ABSENT);
        serialize_unit_struct(&'static str) = Ok(ABSENT);
    }
    open! { Fail;
        serialize_seq(Option<usize>) -> SerializeSeq = Ok(ListSize::EMPTY);
        serialize_tuple(usize) -> SerializeTuple = Ok(ListSize::EMPTY);
        serialize_tuple_struct(&'static str, usize) -> SerializeTupleStruct = Ok(ListSize::EMPTY);
        serialize_map(Option<usize>) -> SerializeMap = Ok(CompoundSize::EMPTY);
        serialize_struct(&'static str, usize) -> SerializeStruct = Ok(CompoundSize::EMPTY);
    }
    refuse_variants!(Fail, Fail);
    pass_through!(Fail);

    #[inline(always)]
    fn serialize_str(self, value: &str) -> Fast<usize> {
        Ok(text_size(value))
    }

    #[inline(always)]
    fn collect_str<T: fmt::Display + ?Sized>(self, value: &T) -> Fast<usize> {
        let mut size = ShownSize(LENGTH);
        match write!(size, "{value}") {
            Ok(()) => Ok(size.0),
            Err(_) => fail(),
        }
    }

    #[inline(always)]
    fn serialize_bytes(self, value: &[u8]) -> Fast<usize> {
        Ok(LENGTH + value.len())
    }

    #[inline(always)]
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Fast<usize> {
        value.serialize(self)
    }

    #[inline(always)]
    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> Fast<usize> {
        self.serialize_str(variant)
    }

    #[inline(always)]
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Fast<usize> {
        match array_kind(name, variant) {
            Some(kind) => value.serialize(ArraySize { kind }),
            None => fail(),
        }
    }

    #[inline(always)]
    fn collect_seq<I>(self, items: I) -> Fast<usize>
    where
        I: IntoIterator,
        I::Item: Serialize,
    {
        let mut items = items.into_iter();
        let Some(first) = items.next() else {
            return Ok(LIST_HEAD);
        };
        let kind = kind_of(&first) & !OPTIONAL;
        let mut size = LIST_HEAD;
        for item in iter::once(first).chain(items) {
            size += element_size(&item, kind)?;
        }
        Ok(size)
    }
}

#[inline(always)]
fn element_size<T: Serialize + ?Sized>(value: &T, kind: u8) -> Fast<usize> {
    if kind == END_ID || kind == REFUSED || kind_of(value) & !OPTIONAL != kind {
        return fail();
    }
    value.serialize(Size)
}

struct ListSize {
    size: usize,
    kind: Option<u8>,
}

impl ListSize {
    const EMPTY: Self = Self {
        size: LIST_HEAD,
        kind: None,
    };

    #[inline(always)]
    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Fast<()> {
        let kind = *self.kind.get_or_insert_with(|| kind_of(value) & !OPTIONAL);
        self.size += element_size(value, kind)?;
        Ok(())
    }
}

macro_rules! sequence {
    ($($trait:ident::$method:ident)*) => {$(
        impl ser::$trait for ListSize {
            type Ok = usize;
            type Error = Fail;

            #[inline(always)]
            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Fast<()> {
                self.push(value)
            }

            #[inline(always)]
            fn end(self) -> Fast<usize> {
                Ok(self.size)
            }
        }
    )*};
}

sequence! {
    SerializeSeq::serialize_element
    SerializeTuple::serialize_element
    SerializeTupleStruct::serialize_field
}

struct CompoundSize {
    size: usize,
}

impl CompoundSize {
    const EMPTY: Self = Self { size: 1 };
}

impl ser::SerializeStruct for CompoundSize {
    type Ok = usize;
    type Error = Fail;

    #[inline(always)]
    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Fast<()> {
        let size = value.serialize(Size)?;
        if size != ABSENT {
            self.size += 1 + text_size(key) + size;
        }
        Ok(())
    }

    #[inline(always)]
    fn end(self) -> Fast<usize> {
        Ok(self.size)
    }
}

impl ser::SerializeMap for CompoundSize {
    type Ok = usize;
    type Error = Fail;

    #[inline(always)]
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Fast<()> {
        self.size += 1 + key.serialize(Size)?;
        Ok(())
    }

    #[inline(always)]
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Fast<()> {
        match value.serialize(Size)? {
            ABSENT => fail(),
            size => {
                self.size += size;
                Ok(())
            }
        }
    }

    #[inline(always)]
    fn end(self) -> Fast<usize> {
        Ok(self.size)
    }
}

pub(crate) struct ArraySize {
    pub(crate) kind: ArrayKind,
}

impl Serializer for ArraySize {
    type Ok = usize;
    type Error = Fail;

    answer! { Fail;
        serialize_bool(bool) = fail();
        serialize_i8(i8) = fail();
        serialize_i16(i16) = fail();
        serialize_i32(i32) = fail();
        serialize_i64(i64) = fail();
        serialize_u8(u8) = fail();
        serialize_u16(u16) = fail();
        serialize_u32(u32) = fail();
        serialize_u64(u64) = fail();
        serialize_f32(f32) = fail();
        serialize_f64(f64) = fail();
        serialize_char(char) = fail();
        serialize_str(&str) = fail();
        serialize_unit_variant(&'static str, u32, &'static str) = fail();
    }
    refuse_containers!();

    #[inline(always)]
    fn serialize_bytes(self, bytes: &[u8]) -> Fast<usize> {
        Ok(LENGTH + bytes.len())
    }

    #[inline(always)]
    fn collect_seq<I>(self, items: I) -> Fast<usize>
    where
        I: IntoIterator,
        I::Item: Serialize,
    {
        let mut items = items.into_iter();
        match items.size_hint() {
            (count, Some(most)) if count == most && items.nth(count).is_none() => count
                .checked_mul(self.kind.width())
                .map_or_else(fail, |size| Ok(LENGTH + size)),
            _ => fail(),
        }
    }
}
