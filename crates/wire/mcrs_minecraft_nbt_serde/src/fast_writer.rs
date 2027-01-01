use core::fmt;
use core::marker::PhantomData;
use core::mem;

use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, MAX_DEPTH, SHORT_ID, STRING_ID, is_plain_pair,
};
use serde::ser::{self, Impossible, Serialize, Serializer};

use crate::ArrayKind;
use crate::exact_writer::Head;
use crate::probe::{
    Fail, Fast, OPTIONAL, REFUSED, SHORT_TEXT, answer, array_id, array_kind, fail, is_plain_key,
    kind_of, open, pass_through, refuse_containers, refuse_variants, with_text,
};
use crate::size_walk::ArraySize;

pub(crate) const SLACK: usize = 34;

const HELD: usize = 32;
const LONGEST: usize = i32::MAX as usize;

#[inline(always)]
pub(crate) fn write_root<'b, T: Serialize + ?Sized>(
    value: &T,
    out: &'b mut [u8],
    head: Head,
) -> Fast<&'b mut [u8]> {
    let kind = kind_of(value) & !OPTIONAL;
    let mut out = Out(out);
    match head {
        Head::Network => out.put([kind])?,
        Head::File if kind == COMPOUND_ID => out.put([kind, 0, 0])?,
        Head::File => return fail(),
    }
    write_payload::<Stored, _>(value, out, Nothing, kind, 0)
}

struct Out<'b>(&'b mut [u8]);

impl<'b> Out<'b> {
    #[inline(always)]
    fn left(&self) -> usize {
        self.0.len()
    }

    #[inline(always)]
    fn take(&mut self, len: usize) -> Fast<&'b mut [u8]> {
        match mem::take(&mut self.0).split_at_mut_checked(len) {
            Some((taken, rest)) => {
                self.0 = rest;
                Ok(taken)
            }
            None => fail(),
        }
    }

    #[inline(always)]
    fn take_array<const N: usize>(&mut self) -> Fast<&'b mut [u8; N]> {
        match mem::take(&mut self.0).split_first_chunk_mut::<N>() {
            Some((taken, rest)) => {
                self.0 = rest;
                Ok(taken)
            }
            None => fail(),
        }
    }

    #[inline(always)]
    fn put<const N: usize>(&mut self, bytes: [u8; N]) -> Fast<()> {
        *self.take_array()? = bytes;
        Ok(())
    }

    #[inline(always)]
    fn put_over<const N: usize>(&mut self, bytes: [u8; N], len: usize) -> Fast<()> {
        match self.0.first_chunk_mut::<N>() {
            Some(room) => *room = bytes,
            None => return fail(),
        }
        self.take(len).map(|_| ())
    }

    #[inline(always)]
    fn put_words<const N: usize>(&mut self, words: [u64; N], len: usize) -> Fast<()> {
        match self.0.split_at_mut_checked(8 * N) {
            Some((room, _)) => {
                for (slot, word) in room.as_chunks_mut::<8>().0.iter_mut().zip(words) {
                    *slot = word.to_le_bytes();
                }
            }
            None => return fail(),
        }
        self.take(len).map(|_| ())
    }

    #[inline(always)]
    fn put_ends<const N: usize>(&mut self, first: [u8; N], last: [u8; N], len: usize) -> Fast<()> {
        let room = self.take(len)?;
        match room.first_chunk_mut::<N>() {
            Some(slot) => *slot = first,
            None => return fail(),
        }
        match room.last_chunk_mut::<N>() {
            Some(slot) => *slot = last,
            None => return fail(),
        }
        Ok(())
    }

    #[inline(always)]
    fn put_bytes(&mut self, bytes: &[u8]) -> Fast<()> {
        if bytes.len() > LONGEST {
            return fail();
        }
        self.put((bytes.len() as u32).to_be_bytes())?;
        self.take(bytes.len())?.copy_from_slice(bytes);
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Held {
    low: u128,
    high: u128,
    len: usize,
}

impl Held {
    const EMPTY: Self = Self {
        low: 0,
        high: 0,
        len: 0,
    };

    #[inline(always)]
    fn push(&mut self, out: &mut Out<'_>, bytes: u128, len: usize) -> Fast<()> {
        if self.len + len > HELD {
            self.flush(out)?;
        }
        let at = self.len;
        if at == 0 {
            self.low = bytes;
        } else if at < 16 {
            self.low |= bytes << (8 * at);
            self.high |= bytes >> (128 - 8 * at);
        } else if at == 16 {
            self.high = bytes;
        } else {
            self.high |= bytes << (8 * (at - 16));
        }
        self.len += len;
        Ok(())
    }

    #[inline(always)]
    fn push_head(&mut self, out: &mut Out<'_>, kind: u8, key: &[u8]) -> Fast<()> {
        let len = key.len() + 3;
        let mut at = 0;
        while at < len {
            self.push(out, head_part(kind, key, at), (len - at).min(16))?;
            at += 16;
        }
        Ok(())
    }

    #[inline(always)]
    fn flush(&mut self, out: &mut Out<'_>) -> Fast<()> {
        let len = self.len;
        let [a, b] = [self.low as u64, (self.low >> 64) as u64];
        let [c, d] = [self.high as u64, (self.high >> 64) as u64];
        if len == 0 {
        } else if len == 1 {
            out.put((a as u8).to_le_bytes())?;
        } else if len == 2 {
            out.put((a as u16).to_le_bytes())?;
        } else if len <= 4 {
            out.put_over((a as u32).to_le_bytes(), len)?;
        } else if len <= 8 {
            out.put_over(a.to_le_bytes(), len)?;
        } else if len <= 16 {
            out.put_words([a, b], len)?;
        } else if len <= 24 {
            out.put_words([a, b, c], len)?;
        } else {
            out.put_words([a, b, c, d], len)?;
        }
        *self = Self::EMPTY;
        Ok(())
    }
}

#[inline(always)]
fn head_part(kind: u8, key: &[u8], from: usize) -> u128 {
    #[inline(always)]
    fn byte(kind: u8, key: &[u8], at: usize) -> u8 {
        match at {
            0 => kind,
            1 => 0,
            2 => key.len() as u8,
            _ => key.get(at - 3).copied().unwrap_or(0),
        }
    }
    #[inline(always)]
    fn half(kind: u8, key: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([
            byte(kind, key, at),
            byte(kind, key, at + 1),
            byte(kind, key, at + 2),
            byte(kind, key, at + 3),
        ])
    }
    #[inline(always)]
    fn word(kind: u8, key: &[u8], at: usize) -> u64 {
        u64::from(half(kind, key, at)) | u64::from(half(kind, key, at + 4)) << 32
    }
    u128::from(word(kind, key, from)) | u128::from(word(kind, key, from + 8)) << 64
}

#[inline(always)]
fn number_width(kind: u8) -> usize {
    match kind {
        BYTE_ID => 1,
        SHORT_ID => 2,
        INT_ID | FLOAT_ID => 4,
        _ => 8,
    }
}

struct Number {
    kind: u8,
}

macro_rules! number_bits {
    ($($name:ident($type:ty) => $kind:ident, $value:ident, $bits:expr;)*) => {$(
        #[inline(always)]
        fn $name(self, $value: $type) -> Fast<u64> {
            if self.kind != $kind {
                return fail();
            }
            Ok(($bits).into())
        }
    )*};
}

impl Serializer for Number {
    type Ok = u64;
    type Error = Fail;

    number_bits! {
        serialize_bool(bool) => BYTE_ID, value, value;
        serialize_i8(i8) => BYTE_ID, value, value.cast_unsigned();
        serialize_u8(u8) => BYTE_ID, value, value;
        serialize_i16(i16) => SHORT_ID, value, value.cast_unsigned().to_be();
        serialize_u16(u16) => SHORT_ID, value, value.to_be();
        serialize_i32(i32) => INT_ID, value, value.cast_unsigned().to_be();
        serialize_u32(u32) => INT_ID, value, value.to_be();
        serialize_i64(i64) => LONG_ID, value, value.cast_unsigned().to_be();
        serialize_u64(u64) => LONG_ID, value, value.to_be();
        serialize_f32(f32) => FLOAT_ID, value, (value + 0.0).to_bits().to_be();
        serialize_f64(f64) => DOUBLE_ID, value, (value + 0.0).to_bits().to_be();
    }
    answer! { Fail;
        serialize_char(char) = fail();
        serialize_str(&str) = fail();
        serialize_bytes(&[u8]) = fail();
        serialize_unit_variant(&'static str, u32, &'static str) = fail();
    }
    refuse_containers!();
}

trait Give<'b> {
    type Ok;

    fn give(out: Out<'b>, held: Held) -> Fast<Self::Ok>;
}

struct Stored;

impl<'b> Give<'b> for Stored {
    type Ok = &'b mut [u8];

    #[inline(always)]
    fn give(mut out: Out<'b>, mut held: Held) -> Fast<&'b mut [u8]> {
        held.flush(&mut out)?;
        Ok(out.0)
    }
}

struct Joined;

impl<'b> Give<'b> for Joined {
    type Ok = (Out<'b>, Held);

    #[inline(always)]
    fn give(out: Out<'b>, held: Held) -> Fast<(Out<'b>, Held)> {
        Ok((out, held))
    }
}

trait Start {
    fn held(self) -> Held;
}

impl Start for Held {
    #[inline(always)]
    fn held(self) -> Held {
        self
    }
}

struct Nothing;

impl Start for Nothing {
    #[inline(always)]
    fn held(self) -> Held {
        Held::EMPTY
    }
}

struct Payload<'b, const KIND: u8, G, S> {
    out: Out<'b>,
    start: S,
    level: u32,
    give: PhantomData<G>,
}

#[inline(always)]
fn write_payload<'b, G: Give<'b>, T: Serialize + ?Sized>(
    value: &T,
    out: Out<'b>,
    start: impl Start,
    kind: u8,
    level: u32,
) -> Fast<G::Ok> {
    macro_rules! payload {
        ($kind:ident) => {
            value.serialize(Payload::<$kind, G, _> {
                out,
                start,
                level,
                give: PhantomData,
            })
        };
    }
    match kind {
        STRING_ID => payload!(STRING_ID),
        LIST_ID => payload!(LIST_ID),
        COMPOUND_ID => payload!(COMPOUND_ID),
        BYTE_ARRAY_ID => payload!(BYTE_ARRAY_ID),
        INT_ARRAY_ID => payload!(INT_ARRAY_ID),
        LONG_ARRAY_ID => payload!(LONG_ARRAY_ID),
        END_ID | REFUSED => fail(),
        _ => {
            write_number(value, out, start.held(), kind).and_then(|(out, held)| G::give(out, held))
        }
    }
}

#[inline(always)]
fn write_number<'b, T: Serialize + ?Sized>(
    value: &T,
    mut out: Out<'b>,
    mut held: Held,
    kind: u8,
) -> Fast<(Out<'b>, Held)> {
    let bits = value.serialize(Number { kind })?;
    held.push(&mut out, bits.into(), number_width(kind))?;
    Ok((out, held))
}

impl<'b, const KIND: u8, G: Give<'b>, S: Start> Payload<'b, KIND, G, S> {
    #[inline(always)]
    fn check(&self, kind: u8) -> Fast<()> {
        if KIND == kind { Ok(()) } else { fail() }
    }

    #[inline(always)]
    fn next_level(&self) -> Fast<u32> {
        if self.level < MAX_DEPTH {
            Ok(self.level + 1)
        } else {
            fail()
        }
    }

    #[inline(always)]
    fn list(mut self) -> Fast<List<'b, G>> {
        self.check(LIST_ID)?;
        let level = self.next_level()?;
        self.start.held().flush(&mut self.out)?;
        Ok(List {
            kind: self.out.take_array()?,
            length: self.out.take_array()?,
            out: Some(self.out),
            seen: 0,
            count: 0,
            level,
            give: PhantomData,
        })
    }

    #[inline(always)]
    fn compound(self) -> Fast<Compound<'b, G>> {
        self.check(COMPOUND_ID)?;
        Ok(Compound {
            level: self.next_level()?,
            out: Some(self.out),
            held: self.start.held(),
            pending: None,
            give: PhantomData,
        })
    }
}

impl<'b, const KIND: u8, G: Give<'b>, S: Start> Serializer for Payload<'b, KIND, G, S> {
    type Ok = G::Ok;
    type Error = Fail;
    type SerializeSeq = List<'b, G>;
    type SerializeTuple = List<'b, G>;
    type SerializeTupleStruct = List<'b, G>;
    type SerializeTupleVariant = Impossible<G::Ok, Fail>;
    type SerializeMap = Compound<'b, G>;
    type SerializeStruct = Compound<'b, G>;
    type SerializeStructVariant = Impossible<G::Ok, Fail>;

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
        serialize_none() = fail();
        serialize_unit() = fail();
        serialize_unit_struct(&'static str) = fail();
    }
    refuse_variants!(Fail, Fail);
    pass_through!(Fail);

    #[inline(always)]
    fn serialize_str(mut self, value: &str) -> Fast<G::Ok> {
        self.check(STRING_ID)?;
        self.start.held().flush(&mut self.out)?;
        G::give(put_text(self.out, value)?, Held::EMPTY)
    }

    #[inline(always)]
    fn collect_str<T: fmt::Display + ?Sized>(self, value: &T) -> Fast<G::Ok> {
        with_text(value, |text| self.serialize_str(text))
    }

    #[inline(always)]
    fn serialize_bytes(mut self, value: &[u8]) -> Fast<G::Ok> {
        self.check(BYTE_ARRAY_ID)?;
        self.start.held().flush(&mut self.out)?;
        self.out.put_bytes(value)?;
        G::give(self.out, Held::EMPTY)
    }

    #[inline(always)]
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Fast<G::Ok> {
        value.serialize(self)
    }

    #[inline(always)]
    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> Fast<G::Ok> {
        self.serialize_str(variant)
    }

    #[inline(always)]
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        mut self,
        name: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Fast<G::Ok> {
        let Some(kind) = array_kind(name, variant) else {
            return fail();
        };
        self.check(array_id(kind))?;
        self.start.held().flush(&mut self.out)?;
        value.serialize(ArraySize { kind })?;
        let out = value.serialize(Array {
            out: self.out,
            kind,
        })?;
        G::give(out, Held::EMPTY)
    }

    #[inline(always)]
    fn collect_seq<I>(mut self, items: I) -> Fast<G::Ok>
    where
        I: IntoIterator,
        I::Item: Serialize,
    {
        let mut items = items.into_iter();
        let (count, most) = items.size_hint();
        if most != Some(count) {
            let mut list = self.list()?;
            for item in items {
                list.push(&item)?;
            }
            return list.close();
        }
        self.check(LIST_ID)?;
        let level = self.next_level()?;
        let mut held = self.start.held();
        let Some(mut item) = items.next() else {
            if count != 0 {
                return fail();
            }
            held.push(&mut self.out, 0, 5)?;
            held.flush(&mut self.out)?;
            return G::give(self.out, Held::EMPTY);
        };
        let kind = kind_of(&item) & !OPTIONAL;
        if kind == END_ID || kind == REFUSED || count > LONGEST {
            return fail();
        }
        let head = u128::from(kind) | u128::from((count as u32).to_be()) << 8;
        held.push(&mut self.out, head, 5)?;
        held.flush(&mut self.out)?;
        let mut out = self.out;
        let mut done = 1;
        loop {
            if kind_of(&item) & !OPTIONAL != kind {
                return fail();
            }
            out = Out(write_payload::<Stored, _>(
                &item, out, Nothing, kind, level,
            )?);
            match items.next() {
                Some(next) => item = next,
                None => break,
            }
            done += 1;
        }
        if done != count {
            return fail();
        }
        G::give(out, Held::EMPTY)
    }

    #[inline(always)]
    fn serialize_seq(self, _: Option<usize>) -> Fast<List<'b, G>> {
        self.list()
    }

    #[inline(always)]
    fn serialize_tuple(self, _: usize) -> Fast<List<'b, G>> {
        self.list()
    }

    #[inline(always)]
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Fast<List<'b, G>> {
        self.list()
    }

    #[inline(always)]
    fn serialize_map(self, _: Option<usize>) -> Fast<Compound<'b, G>> {
        self.compound()
    }

    #[inline(always)]
    fn serialize_struct(self, _: &'static str, _: usize) -> Fast<Compound<'b, G>> {
        self.compound()
    }
}

struct List<'b, G> {
    out: Option<Out<'b>>,
    kind: &'b mut [u8; 1],
    length: &'b mut [u8; 4],
    seen: u32,
    count: usize,
    level: u32,
    give: PhantomData<G>,
}

impl<'b, G: Give<'b>> List<'b, G> {
    #[inline(always)]
    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Fast<()> {
        let Some(out) = self.out.take() else {
            return fail();
        };
        let kind = kind_of(value) & !OPTIONAL;
        self.seen |= 1 << kind;
        self.out = Some(Out(write_payload::<Stored, _>(
            value, out, Nothing, kind, self.level,
        )?));
        self.count += 1;
        Ok(())
    }

    #[inline(always)]
    fn close(self) -> Fast<G::Ok> {
        let Some(out) = self.out else {
            return fail();
        };
        if self.seen & self.seen.wrapping_sub(1) != 0 || self.count > LONGEST {
            return fail();
        }
        *self.kind = [self.seen.checked_ilog2().unwrap_or(0) as u8];
        *self.length = (self.count as u32).to_be_bytes();
        G::give(out, Held::EMPTY)
    }
}

macro_rules! sequence {
    ($($trait:ident::$method:ident)*) => {$(
        impl<'b, G: Give<'b>> ser::$trait for List<'b, G> {
            type Ok = G::Ok;
            type Error = Fail;

            #[inline(always)]
            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Fast<()> {
                self.push(value)
            }

            #[inline(always)]
            fn end(self) -> Fast<G::Ok> {
                self.close()
            }
        }
    )*};
}

sequence! {
    SerializeSeq::serialize_element
    SerializeTuple::serialize_element
    SerializeTupleStruct::serialize_field
}

struct Compound<'b, G> {
    out: Option<Out<'b>>,
    held: Held,
    pending: Option<&'b mut [u8; 1]>,
    level: u32,
    give: PhantomData<G>,
}

impl<'b, G: Give<'b>> Compound<'b, G> {
    #[inline(always)]
    fn put_value<T: Serialize + ?Sized>(
        &mut self,
        mut out: Out<'b>,
        mut held: Held,
        kind: u8,
        value: &T,
    ) -> Fast<()> {
        if (BYTE_ID..=DOUBLE_ID).contains(&kind) {
            (out, held) = write_number(value, out, held, kind)?;
        } else if kind == COMPOUND_ID {
            (out, held) = write_payload::<Joined, _>(value, out, held, COMPOUND_ID, self.level)?;
        } else {
            held.flush(&mut out)?;
            held = Held::EMPTY;
            out = Out(write_payload::<Stored, _>(
                value, out, Nothing, kind, self.level,
            )?);
        }
        self.out = Some(out);
        self.held = held;
        Ok(())
    }

    #[inline(always)]
    fn settle(&mut self) -> Fast<()> {
        match &mut self.out {
            Some(out) => self.held.flush(out),
            None => fail(),
        }
    }

    #[inline(always)]
    fn close(self) -> Fast<G::Ok> {
        let (Some(mut out), None) = (self.out, self.pending) else {
            return fail();
        };
        let mut held = self.held;
        held.push(&mut out, END_ID.into(), 1)?;
        G::give(out, held)
    }
}

impl<'b, G: Give<'b>> ser::SerializeStruct for Compound<'b, G> {
    type Ok = G::Ok;
    type Error = Fail;

    #[inline(always)]
    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Fast<()> {
        let known = kind_of(value);
        let kind = known & !OPTIONAL;
        if known & OPTIONAL != 0 {
            self.settle()?;
        }
        if kind == END_ID {
            return Ok(());
        }
        if kind == REFUSED || key.is_empty() {
            return fail();
        }
        let Some(mut out) = self.out.take() else {
            return fail();
        };
        let mut held = self.held;
        if is_plain_key(key.as_bytes()) {
            held.push_head(&mut out, kind, key.as_bytes())?;
        } else {
            held.push(&mut out, kind.into(), 1)?;
            held.flush(&mut out)?;
            out = put_text(out, key)?;
        }
        self.put_value(out, held, kind, value)?;
        if known & OPTIONAL != 0 {
            self.settle()?;
        }
        Ok(())
    }

    #[inline(always)]
    fn skip_field(&mut self, _: &'static str) -> Fast<()> {
        self.settle()
    }

    #[inline(always)]
    fn end(self) -> Fast<G::Ok> {
        self.close()
    }
}

impl<'b, G: Give<'b>> ser::SerializeMap for Compound<'b, G> {
    type Ok = G::Ok;
    type Error = Fail;

    #[inline(always)]
    fn serialize_entry<K: Serialize + ?Sized, V: Serialize + ?Sized>(
        &mut self,
        key: &K,
        value: &V,
    ) -> Fast<()> {
        let kind = kind_of(value) & !OPTIONAL;
        self.settle()?;
        if kind == REFUSED || kind == END_ID || self.pending.is_some() {
            return fail();
        }
        let Some(mut out) = self.out.take() else {
            return fail();
        };
        out.put([kind])?;
        out = key.serialize(Key { out })?;
        self.put_value(out, Held::EMPTY, kind, value)?;
        self.settle()
    }

    #[inline(always)]
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Fast<()> {
        self.settle()?;
        let (Some(mut out), None) = (self.out.take(), &self.pending) else {
            return fail();
        };
        self.pending = Some(out.take_array()?);
        self.out = Some(key.serialize(Key { out })?);
        Ok(())
    }

    #[inline(always)]
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Fast<()> {
        let (Some(out), Some(slot)) = (self.out.take(), self.pending.take()) else {
            return fail();
        };
        let kind = kind_of(value) & !OPTIONAL;
        if kind == END_ID || kind == REFUSED {
            return fail();
        }
        *slot = [kind];
        self.put_value(out, Held::EMPTY, kind, value)?;
        self.settle()
    }

    #[inline(always)]
    fn end(self) -> Fast<G::Ok> {
        self.close()
    }
}

struct Key<'b> {
    out: Out<'b>,
}

impl<'b> Serializer for Key<'b> {
    type Ok = Out<'b>;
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
        serialize_bytes(&[u8]) = fail();
    }
    refuse_containers!();

    #[inline(always)]
    fn serialize_str(self, key: &str) -> Fast<Out<'b>> {
        if key.is_empty() {
            return fail();
        }
        put_text(self.out, key)
    }

    #[inline(always)]
    fn collect_str<T: fmt::Display + ?Sized>(self, key: &T) -> Fast<Out<'b>> {
        with_text(key, |text| self.serialize_str(text))
    }

    #[inline(always)]
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Fast<Out<'b>> {
        self.serialize_str(variant)
    }
}

struct Array<'b> {
    out: Out<'b>,
    kind: ArrayKind,
}

impl<'b> Array<'b> {
    #[inline(always)]
    fn fill<const N: usize, I: Iterator<Item: Serialize>>(
        mut self,
        count: usize,
        items: I,
    ) -> Fast<Out<'b>> {
        if count > LONGEST {
            return fail();
        }
        self.out.put((count as u32).to_be_bytes())?;
        let room = self.out.take(count * N)?.as_chunks_mut::<N>().0;
        let mut good = true;
        let mut done = 0;
        room.iter_mut().zip(items).for_each(|(slot, item)| {
            match item.serialize(Element::<N>) {
                Ok(bytes) => *slot = bytes,
                Err(Fail) => good = false,
            }
            done += 1;
        });
        if done != count || !good {
            return fail();
        }
        Ok(self.out)
    }
}

impl<'b> Serializer for Array<'b> {
    type Ok = Out<'b>;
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
    fn serialize_bytes(mut self, bytes: &[u8]) -> Fast<Out<'b>> {
        if self.kind != ArrayKind::Byte {
            return fail();
        }
        self.out.put_bytes(bytes)?;
        Ok(self.out)
    }

    #[inline(always)]
    fn collect_seq<I>(self, items: I) -> Fast<Out<'b>>
    where
        I: IntoIterator,
        I::Item: Serialize,
    {
        let items = items.into_iter();
        let (count, most) = items.size_hint();
        if most != Some(count) {
            return fail();
        }
        match self.kind {
            ArrayKind::Byte => self.fill::<1, _>(count, items),
            ArrayKind::Int => self.fill::<4, _>(count, items),
            ArrayKind::Long => self.fill::<8, _>(count, items),
        }
    }
}

struct Element<const N: usize>;

macro_rules! element {
    ($($name:ident($type:ty))*) => {$(
        #[inline(always)]
        fn $name(self, value: $type) -> Fast<[u8; N]> {
            match value.to_be_bytes().as_slice().try_into() {
                Ok(bytes) => Ok(bytes),
                Err(_) => fail(),
            }
        }
    )*};
}

impl<const N: usize> Serializer for Element<N> {
    type Ok = [u8; N];
    type Error = Fail;

    element! {
        serialize_i8(i8)
        serialize_u8(u8)
        serialize_i32(i32)
        serialize_u32(u32)
        serialize_i64(i64)
        serialize_u64(u64)
    }
    answer! { Fail;
        serialize_i16(i16) = fail();
        serialize_u16(u16) = fail();
        serialize_f32(f32) = fail();
        serialize_f64(f64) = fail();
        serialize_char(char) = fail();
        serialize_str(&str) = fail();
        serialize_bytes(&[u8]) = fail();
        serialize_unit_variant(&'static str, u32, &'static str) = fail();
    }
    refuse_containers!();

    #[inline(always)]
    fn serialize_bool(self, value: bool) -> Fast<[u8; N]> {
        self.serialize_u8(value.into())
    }
}

#[inline(always)]
fn put_text<'b>(mut out: Out<'b>, text: &str) -> Fast<Out<'b>> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    if out.left() < 2 + SHORT_TEXT || len > SHORT_TEXT {
        return put_long_text(out, text);
    }
    let head = (len as u16).to_be_bytes();
    macro_rules! ends {
        ($($size:literal)*) => {$(
            if let (Some(first), Some(last)) =
                (bytes.first_chunk::<$size>(), bytes.last_chunk::<$size>())
            {
                if !is_plain_pair(first, last) {
                    return put_long_text(out, text);
                }
                out.put(head)?;
                out.put_ends(*first, *last, len)?;
                return Ok(out);
            }
        )*};
    }
    ends!(16 8 4 2 1);
    out.put(head)?;
    Ok(out)
}

#[inline(always)]
fn last_block(whole: &[u8], rest: &[u8]) -> [u8; 16] {
    if let Some(last) = whole.last_chunk::<16>() {
        let shift = 8 * (16 - rest.len() as u32);
        let block = u128::from_le_bytes(*last);
        return block.checked_shr(shift).unwrap_or(0).to_le_bytes();
    }
    let mut block = [0; 16];
    for (slot, &byte) in block.iter_mut().zip(rest) {
        *slot = byte;
    }
    block
}

#[inline(always)]
fn plain_run(block: [u8; 16]) -> usize {
    #[inline(always)]
    fn odd(word: u64) -> u64 {
        const ONES: u64 = u64::from_ne_bytes([1; 8]);
        const HIGHS: u64 = u64::from_ne_bytes([0x80; 8]);
        let four = word & (word << 1) & (word << 2) & (word << 3);
        (four | (word.wrapping_sub(ONES) & !word)) & HIGHS
    }
    let word = u128::from_le_bytes(block);
    let low = odd(word as u64);
    if low != 0 {
        low.trailing_zeros() as usize / 8
    } else {
        8 + odd((word >> 64) as u64).trailing_zeros() as usize / 8
    }
}

#[inline(never)]
fn put_long_text<'b>(mut out: Out<'b>, text: &str) -> Fast<Out<'b>> {
    let length = out.take_array::<2>()?;
    let before = out.left();
    let whole = text.as_bytes();
    let mut bytes = whole;
    loop {
        let (block, len) = match bytes.first_chunk::<16>() {
            Some(block) => (*block, 16),
            None => (last_block(whole, bytes), bytes.len()),
        };
        let run = plain_run(block).min(len);
        out.put_over(block, run)?;
        let Some((_, rest)) = bytes.split_at_checked(run) else {
            return fail();
        };
        match *rest {
            [] => break,
            _ if run == 16 => bytes = rest,
            [0, ref rest @ ..] => {
                out.put([0xC0, 0x80])?;
                bytes = rest;
            }
            [a, b, c, d, ref rest @ ..] => {
                let high =
                    ((u16::from(a) & 7) << 8 | (u16::from(b) & 0x3F) << 2 | u16::from(c) >> 4 & 3)
                        .wrapping_sub(0x40);
                out.put([
                    0xED,
                    0xA0 | (high >> 6) as u8,
                    0x80 | (high & 0x3F) as u8,
                    0xED,
                    0xB0 | c & 0x0F,
                    d,
                ])?;
                bytes = rest;
            }
            _ => return fail(),
        }
    }
    let Ok(len) = u16::try_from(before - out.left()) else {
        return fail();
    };
    *length = len.to_be_bytes();
    Ok(out)
}
