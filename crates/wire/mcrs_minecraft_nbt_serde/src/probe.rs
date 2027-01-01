use core::fmt::{self, Write as _};

use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, NBT_ARRAY_TAG, SHORT_ID, STRING_ID,
};
use serde::ser::{self, Impossible, Serialize, Serializer};

use crate::ArrayKind;

pub(crate) const REFUSED: u8 = 31;
pub(crate) const OPTIONAL: u8 = 0x40;

pub(crate) const SHORT_TEXT: usize = 32;

const LONGEST_KEY: usize = 64;

const SHOWN: usize = 128;

struct Shown {
    bytes: [u8; SHOWN],
    len: usize,
}

impl fmt::Write for Shown {
    #[inline]
    fn write_str(&mut self, part: &str) -> fmt::Result {
        let end = self.len + part.len();
        let room = self.bytes.get_mut(self.len..end).ok_or(fmt::Error)?;
        room.copy_from_slice(part.as_bytes());
        self.len = end;
        Ok(())
    }
}

#[inline]
pub(crate) fn with_text<T: fmt::Display + ?Sized, R>(value: &T, read: impl FnOnce(&str) -> R) -> R {
    let mut shown = Shown {
        bytes: [0; SHOWN],
        len: 0,
    };
    let written = write!(shown, "{value}");
    let text = shown.bytes.get(..shown.len).map(core::str::from_utf8);
    match (written, text) {
        (Ok(()), Some(Ok(text))) => read(text),
        _ => read(&value.to_string()),
    }
}

#[derive(Debug)]
pub(crate) struct Fail;

pub(crate) type Fast<T> = Result<T, Fail>;

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the fast pass does not write the value")
    }
}

impl core::error::Error for Fail {}

impl ser::Error for Fail {
    #[cold]
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self
    }
}

#[cold]
#[inline(always)]
fn cold() {}

#[inline(always)]
pub(crate) fn fail<T>() -> Fast<T> {
    cold();
    Err(Fail)
}

#[inline(always)]
pub(crate) fn kind_of<T: Serialize + ?Sized>(value: &T) -> u8 {
    match value.serialize(Probe) {
        Ok(kind) | Err(Known(kind)) => kind,
    }
}

#[inline(always)]
pub(crate) fn array_kind(name: &str, variant: &str) -> Option<ArrayKind> {
    [ArrayKind::Byte, ArrayKind::Int, ArrayKind::Long]
        .into_iter()
        .find(|kind| name == NBT_ARRAY_TAG && variant == kind.variant())
}

#[inline(always)]
pub(crate) fn array_id(kind: ArrayKind) -> u8 {
    match kind {
        ArrayKind::Byte => BYTE_ARRAY_ID,
        ArrayKind::Int => INT_ARRAY_ID,
        ArrayKind::Long => LONG_ARRAY_ID,
    }
}

#[inline(always)]
pub(crate) fn is_plain_key(key: &[u8]) -> bool {
    let mut plain = key.len() <= LONGEST_KEY;
    let mut at = 0;
    while at < LONGEST_KEY {
        plain &= key.get(at).is_none_or(|byte| byte.cast_signed() > 0);
        at += 1;
    }
    plain
}

#[derive(Debug)]
pub(crate) struct Known(u8);

impl fmt::Display for Known {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the value has the kind {}", self.0)
    }
}

impl core::error::Error for Known {}

impl ser::Error for Known {
    #[inline(always)]
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self(REFUSED)
    }
}

macro_rules! answer {
    ($error:ty; $($name:ident($($argument:ty),*) = $value:expr;)*) => {$(
        #[inline(always)]
        fn $name(self, $(_: $argument),*) -> Result<Self::Ok, $error> {
            $value
        }
    )*};
}

macro_rules! open {
    ($error:ty; $($name:ident($($argument:ty),*) -> $open:ident = $value:expr;)*) => {$(
        #[inline(always)]
        fn $name(self, $(_: $argument),*) -> Result<Self::$open, $error> {
            $value
        }
    )*};
}

macro_rules! pass_through {
    ($error:ty) => {
        #[inline(always)]
        fn is_human_readable(&self) -> bool {
            false
        }

        #[inline(always)]
        fn serialize_newtype_struct<T: Serialize + ?Sized>(
            self,
            _: &'static str,
            value: &T,
        ) -> Result<Self::Ok, $error> {
            value.serialize(self)
        }
    };
}

macro_rules! refuse_variants {
    ($error:ty, $refused:expr) => {
        open! { $error;
            serialize_tuple_variant(&'static str, u32, &'static str, usize)
                -> SerializeTupleVariant = Err($refused);
            serialize_struct_variant(&'static str, u32, &'static str, usize)
                -> SerializeStructVariant = Err($refused);
        }
    };
}

macro_rules! refuse_containers {
    () => {
        type SerializeSeq = Impossible<Self::Ok, Fail>;
        type SerializeTuple = Impossible<Self::Ok, Fail>;
        type SerializeTupleStruct = Impossible<Self::Ok, Fail>;
        type SerializeTupleVariant = Impossible<Self::Ok, Fail>;
        type SerializeMap = Impossible<Self::Ok, Fail>;
        type SerializeStruct = Impossible<Self::Ok, Fail>;
        type SerializeStructVariant = Impossible<Self::Ok, Fail>;

        answer! { Fail;
            serialize_none() = fail();
            serialize_unit() = fail();
            serialize_unit_struct(&'static str) = fail();
        }
        open! { Fail;
            serialize_seq(Option<usize>) -> SerializeSeq = fail();
            serialize_tuple(usize) -> SerializeTuple = fail();
            serialize_tuple_struct(&'static str, usize) -> SerializeTupleStruct = fail();
            serialize_map(Option<usize>) -> SerializeMap = fail();
            serialize_struct(&'static str, usize) -> SerializeStruct = fail();
        }
        refuse_variants!(Fail, Fail);
        pass_through!(Fail);

        #[inline(always)]
        fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Fast<Self::Ok> {
            value.serialize(self)
        }

        #[inline(always)]
        fn serialize_newtype_variant<T: Serialize + ?Sized>(
            self,
            _: &'static str,
            _: u32,
            _: &'static str,
            _: &T,
        ) -> Fast<Self::Ok> {
            fail()
        }
    };
}

struct Probe;

impl Serializer for Probe {
    type Ok = u8;
    type Error = Known;
    type SerializeSeq = Impossible<u8, Known>;
    type SerializeTuple = Impossible<u8, Known>;
    type SerializeTupleStruct = Impossible<u8, Known>;
    type SerializeTupleVariant = Impossible<u8, Known>;
    type SerializeMap = Impossible<u8, Known>;
    type SerializeStruct = Impossible<u8, Known>;
    type SerializeStructVariant = Impossible<u8, Known>;

    answer! { Known;
        serialize_bool(bool) = Ok(BYTE_ID);
        serialize_i8(i8) = Ok(BYTE_ID);
        serialize_u8(u8) = Ok(BYTE_ID);
        serialize_i16(i16) = Ok(SHORT_ID);
        serialize_u16(u16) = Ok(SHORT_ID);
        serialize_i32(i32) = Ok(INT_ID);
        serialize_u32(u32) = Ok(INT_ID);
        serialize_i64(i64) = Ok(LONG_ID);
        serialize_u64(u64) = Ok(LONG_ID);
        serialize_f32(f32) = Ok(FLOAT_ID);
        serialize_f64(f64) = Ok(DOUBLE_ID);
        serialize_char(char) = Ok(REFUSED);
        serialize_str(&str) = Ok(STRING_ID);
        serialize_bytes(&[u8]) = Ok(BYTE_ARRAY_ID);
        serialize_none() = Ok(OPTIONAL);
        serialize_unit() = Ok(END_ID);
        serialize_unit_struct(&'static str) = Ok(END_ID);
        serialize_unit_variant(&'static str, u32, &'static str) = Ok(STRING_ID);
    }
    open! { Known;
        serialize_seq(Option<usize>) -> SerializeSeq = Err(Known(LIST_ID));
        serialize_tuple(usize) -> SerializeTuple = Err(Known(LIST_ID));
        serialize_tuple_struct(&'static str, usize) -> SerializeTupleStruct = Err(Known(LIST_ID));
        serialize_map(Option<usize>) -> SerializeMap = Err(Known(COMPOUND_ID));
        serialize_struct(&'static str, usize) -> SerializeStruct = Err(Known(COMPOUND_ID));
    }
    refuse_variants!(Known, Known(REFUSED));
    pass_through!(Known);

    #[inline(always)]
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<u8, Known> {
        Ok(kind_of(value) | OPTIONAL)
    }

    #[inline(always)]
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
        _: &T,
    ) -> Result<u8, Known> {
        Ok(array_kind(name, variant).map_or(REFUSED, array_id))
    }

    #[inline(always)]
    fn collect_seq<I: IntoIterator>(self, _: I) -> Result<u8, Known>
    where
        I::Item: Serialize,
    {
        Ok(LIST_ID)
    }

    #[inline(always)]
    fn collect_map<K: Serialize, V: Serialize, I: IntoIterator<Item = (K, V)>>(
        self,
        _: I,
    ) -> Result<u8, Known> {
        Ok(COMPOUND_ID)
    }

    #[inline(always)]
    fn collect_str<T: fmt::Display + ?Sized>(self, _: &T) -> Result<u8, Known> {
        Ok(STRING_ID)
    }
}

pub(crate) use {answer, open, pass_through, refuse_containers, refuse_variants};
