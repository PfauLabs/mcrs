use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, Budget, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, MAX_DEPTH, NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG,
    NBT_COMPOUND_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG, Number, SHORT_ID, STRING_ID, StrRef,
};
use serde::de::{self, Deserialize, DeserializeSeed, Visitor};
use serde::forward_to_deserialize_any;

use crate::nbt_array::NBT_LIST_TAG;
use crate::number::{NumberDeserializer, size, split_number};

#[derive(Debug)]
struct Dropped;

impl fmt::Display for Dropped {
    #[cold]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the NBT is read again for its error")
    }
}

impl std::error::Error for Dropped {}

impl de::Error for Dropped {
    #[cold]
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self
    }

    #[cold]
    fn invalid_type(_: de::Unexpected<'_>, _: &dyn de::Expected) -> Self {
        Self
    }

    #[cold]
    fn invalid_value(_: de::Unexpected<'_>, _: &dyn de::Expected) -> Self {
        Self
    }

    #[cold]
    fn invalid_length(_: usize, _: &dyn de::Expected) -> Self {
        Self
    }

    #[cold]
    fn unknown_variant(_: &str, _: &'static [&'static str]) -> Self {
        Self
    }

    #[cold]
    fn unknown_field(_: &str, _: &'static [&'static str]) -> Self {
        Self
    }

    #[cold]
    fn missing_field(_: &'static str) -> Self {
        Self
    }

    #[cold]
    fn duplicate_field(_: &'static str) -> Self {
        Self
    }
}

type R<T> = Result<T, Dropped>;

#[inline(always)]
pub(crate) fn read<'de, S: DeserializeSeed<'de>, const C: bool>(
    id: u8,
    seed: S,
    rest: &'de [u8],
    budget: Budget,
) -> Option<(S::Value, &'de [u8], Budget)> {
    let whole = Left::of(budget);
    let mut cur = Cur::<C> {
        input: rest,
        failed: false,
        allowance: rest.len() as u64,
        left: Left {
            bytes: whole.bytes,
            tags: whole.tags - 1,
        },
    };
    let value = cur.value(id, 0, |value| seed.deserialize(value));
    if cur.failed || cur.over() {
        return None;
    }
    let value = value.ok()?;
    let budget = if C {
        Budget {
            bytes: budget.bytes - whole.bytes.abs_diff(cur.left.bytes),
            tags: budget.tags - whole.tags.abs_diff(cur.left.tags),
        }
    } else {
        budget
    };
    Some((value, cur.input, budget))
}

#[inline(always)]
pub(crate) fn item<'de, T: Deserialize<'de>>(id: u8, input: &'de [u8]) -> Option<(T, &'de [u8])> {
    if id == COMPOUND_ID
        && let &[kind @ BYTE_ID..=LONG_ARRAY_ID, 0, 0, ref wrapped @ ..] = input
    {
        let (value, rest) = plain_item(kind, wrapped)?;
        return match rest.split_first() {
            Some((&END_ID, rest)) => Some((value, rest)),
            _ => None,
        };
    }
    plain_item(id, input)
}

#[inline(always)]
fn plain_item<'de, T: Deserialize<'de>>(id: u8, input: &'de [u8]) -> Option<(T, &'de [u8])> {
    let mut cur = Cur::<false> {
        input,
        failed: false,
        allowance: input.len() as u64,
        left: Left::of(Budget::unlimited()),
    };
    let value = cur.value(id, 0, |value| T::deserialize(value));
    if cur.failed {
        return None;
    }
    Some((value.ok()?, cur.input))
}

struct Cur<'de, const C: bool> {
    input: &'de [u8],
    failed: bool,
    allowance: u64,
    left: Left,
}

#[inline(never)]
fn skip<'de, const C: bool>(
    input: &'de [u8],
    id: u8,
    level: u32,
    left: &mut Left,
) -> Option<&'de [u8]> {
    skip_value::<C>(input, id, level, left)
}

impl<'de, const C: bool> Cur<'de, C> {
    #[inline(always)]
    fn take<const N: usize>(&mut self) -> R<[u8; N]> {
        let (&head, rest) = self.input.split_first_chunk().ok_or(Dropped)?;
        self.input = rest;
        Ok(head)
    }

    #[inline(always)]
    fn bytes(&mut self, count: usize) {
        if C {
            self.left.bytes -= count as i64;
        }
    }

    #[inline(always)]
    fn over(&self) -> bool {
        C && self.left.over()
    }

    #[inline(always)]
    fn text(&mut self) -> R<StrRef<'de>> {
        let mut rest = self.input;
        let text = StrRef::read(&mut rest).map_err(|_| Dropped)?;
        self.bytes(2 * text.as_bytes().len());
        if self.over() {
            return Err(Dropped);
        }
        self.input = rest;
        Ok(text)
    }

    #[inline(always)]
    fn array(&mut self, width: usize) -> R<&'de [u8]> {
        let length = u32::from_be_bytes(self.take()?) as usize * width;
        let (head, rest) = self.input.split_at_checked(length).ok_or(Dropped)?;
        self.bytes(length);
        if self.over() {
            return Err(Dropped);
        }
        self.input = rest;
        Ok(head)
    }

    #[inline(always)]
    fn skip(&mut self, id: u8, level: u32) -> R<()> {
        self.input = skip::<C>(self.input, id, level, &mut self.left).ok_or(Dropped)?;
        Ok(())
    }
    #[inline(always)]
    fn value<T>(&mut self, id: u8, level: u32, read: impl FnOnce(De<'_, 'de, C>) -> R<T>) -> R<T> {
        let before = self.input.len();
        let value = read(De {
            cur: &mut *self,
            id,
            level,
        });
        self.failed |= self.input.len() == before;
        value
    }

    #[inline(always)]
    fn compound<V: Visitor<'de>>(
        &mut self,
        level: u32,
        fields: &'static [&'static str],
        visitor: V,
    ) -> R<V::Value> {
        if level >= MAX_DEPTH {
            return self.fail();
        }
        let mut ended = false;
        let value = visitor.visit_map(Map {
            cur: &mut *self,
            fields,
            level: level + 1,
            id: END_ID,
            ended: &mut ended,
        });
        self.failed |= !ended;
        value
    }

    fn tagged<V: Visitor<'de>>(&mut self, level: u32, visitor: V) -> R<V::Value> {
        if level >= MAX_DEPTH {
            return self.fail();
        }
        let (id, name, rest) = key::<C>(self.input, &mut self.left).ok_or(Dropped)?;
        if id == END_ID {
            return self.fail();
        }
        self.input = rest;
        let value = visitor.visit_enum(Tagged {
            cur: &mut *self,
            name,
            id,
            level: level + 1,
        });
        let unread = self.input.len() == rest.len();
        self.bytes(1);
        match self.input.split_first() {
            Some((&END_ID, rest)) if !unread => self.input = rest,
            _ => self.failed = true,
        }
        value
    }

    #[cold]
    #[inline(always)]
    fn fail<T>(&mut self) -> R<T> {
        self.failed = true;
        Err(Dropped)
    }

    #[inline(always)]
    fn list<V: Visitor<'de>>(&mut self, level: u32, visitor: V) -> R<V::Value> {
        if level >= MAX_DEPTH {
            return self.fail();
        }
        let Ok([element, a, b, c, d]) = self.take() else {
            return self.fail();
        };
        let count = u32::from_be_bytes([a, b, c, d]) as usize;
        self.bytes(5 + 4 * count);
        if C {
            self.left.tags -= count as i64;
        }
        let (allowance, over) = self.allowance.overflowing_sub(count as u64);
        if over || self.over() || count > self.input.len() {
            return self.fail();
        }
        self.allowance = allowance;
        if element == STRING_ID || element >= BYTE_ARRAY_ID || count == 0 {
            if count != 0 && element > LONG_ARRAY_ID {
                return self.fail();
            }
            let mut left = count;
            let value = visitor.visit_seq(Seq {
                cur: &mut *self,
                id: element,
                level: level + 1,
                left: &mut left,
            });
            self.failed |= left != 0;
            return value;
        }
        if element == END_ID {
            return self.fail();
        }
        let Some((rest, after)) = self.input.split_at_checked(count * size(element)) else {
            return self.fail();
        };
        self.input = after;
        self.bytes(rest.len());
        if self.over() {
            return self.fail();
        }
        numbers(element, rest, visitor)
    }
}

#[inline(never)]
fn numbers<'de, V: Visitor<'de>>(id: u8, rest: &'de [u8], visitor: V) -> R<V::Value> {
    match id {
        BYTE_ID => visitor.visit_seq(Nums::<BYTE_ID, 1>(rest.as_chunks().0)),
        SHORT_ID => visitor.visit_seq(Nums::<SHORT_ID, 2>(rest.as_chunks().0)),
        INT_ID => visitor.visit_seq(Nums::<INT_ID, 4>(rest.as_chunks().0)),
        LONG_ID => visitor.visit_seq(Nums::<LONG_ID, 8>(rest.as_chunks().0)),
        FLOAT_ID => visitor.visit_seq(Nums::<FLOAT_ID, 4>(rest.as_chunks().0)),
        _ => visitor.visit_seq(Nums::<DOUBLE_ID, 8>(rest.as_chunks().0)),
    }
}

struct Map<'r, 'de, const C: bool> {
    fields: &'static [&'static str],
    cur: &'r mut Cur<'de, C>,
    level: u32,
    id: u8,
    ended: &'r mut bool,
}
#[inline(always)]
fn same(field: &[u8], name: &[u8]) -> bool {
    macro_rules! arms {
        ($($n:literal)*) => {
            match field.len() {
                $($n => match (field.first_chunk::<$n>(), <&[u8; $n]>::try_from(name)) {
                    (Some(field), Ok(name)) => field == name,
                    _ => false,
                },)*
                _ => false,
            }
        };
    }
    arms!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24)
}

#[inline(always)]
fn key<'de, const C: bool>(
    input: &'de [u8],
    left: &mut Left,
) -> Option<(u8, &'de [u8], &'de [u8])> {
    if C {
        left.bytes -= 1;
    }
    let Some(&[id, high, low]) = input.first_chunk() else {
        let (&id, rest) = input.split_first()?;
        return (id == END_ID).then_some((id, &[], rest));
    };
    if id == END_ID {
        return Some((id, &[], input.get(1..)?));
    }
    let length = usize::from(u16::from_be_bytes([high, low]));
    if C {
        left.bytes -= 2 * length as i64;
        left.tags -= 1;
        if left.over() {
            return None;
        }
    }
    let (head, rest) = input.split_at_checked(3 + length)?;
    Some((id, head.get(1..)?, rest))
}
macro_rules! read_key {
    ($map:ident $($field:literal)*, |$key:ident| $read:expr) => {{
        let Some((name, text)) = $map.next()? else {
            return Ok(None);
        };
        $(
            if let Some(&field) = $map.fields.get($field)
                && same(field.as_bytes(), text)
            {
                let $key = field_key(field);
                return $read.map(Some);
            }
        )*
        let $key = text_key(StrRef::read(&mut { name }).map_err(|_| Dropped)?);
        $read.map(Some)
    }};
}

impl<'de, const C: bool> de::MapAccess<'de> for Map<'_, 'de, C> {
    type Error = Dropped;

    #[inline(always)]
    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> R<Option<K::Value>> {
        read_key!(self 0 1 2 3 4 5, |key| seed.deserialize(key))
    }

    #[inline(always)]
    fn next_key<K: Deserialize<'de>>(&mut self) -> R<Option<K>> {
        read_key!(self 0 1 2 3 4 5, |key| K::deserialize(key))
    }

    #[inline(always)]
    fn next_value<V: Deserialize<'de>>(&mut self) -> R<V> {
        self.take(|value| V::deserialize(value))
    }

    #[inline(always)]
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> R<V::Value> {
        self.take(|value| seed.deserialize(value))
    }
}

impl<'de, const C: bool> Map<'_, 'de, C> {
    #[inline(always)]
    fn next(&mut self) -> R<Option<(&'de [u8], &'de [u8])>> {
        if *self.ended {
            return Ok(None);
        }
        if self.id != END_ID {
            self.cur.skip(self.id, self.level)?;
        }
        let (id, name, rest) = key::<C>(self.cur.input, &mut self.cur.left).ok_or(Dropped)?;
        self.cur.input = rest;
        self.id = id;
        if id == END_ID {
            *self.ended = true;
            return Ok(None);
        }
        let Some((_, text @ [_, ..])) = name.split_first_chunk::<2>() else {
            return Err(Dropped);
        };
        Ok(Some((name, text)))
    }

    #[inline(always)]
    fn take<V>(&mut self, read: impl FnOnce(De<'_, 'de, C>) -> R<V>) -> R<V> {
        let id = self.id;
        self.id = END_ID;
        if id == END_ID {
            return Err(Dropped);
        }
        self.cur.value(id, self.level, read)
    }
}

struct Seq<'r, 'de, const C: bool> {
    cur: &'r mut Cur<'de, C>,
    id: u8,
    level: u32,
    left: &'r mut usize,
}

impl<'de, const C: bool> de::SeqAccess<'de> for Seq<'_, 'de, C> {
    type Error = Dropped;

    #[inline(always)]
    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> R<Option<T::Value>> {
        if *self.left == 0 {
            return Ok(None);
        }
        *self.left -= 1;
        self.cur
            .value(self.id, self.level, |value| seed.deserialize(value))
            .map(Some)
    }

    #[inline(always)]
    fn next_element<T: Deserialize<'de>>(&mut self) -> R<Option<T>> {
        if *self.left == 0 {
            return Ok(None);
        }
        *self.left -= 1;
        self.cur
            .value(self.id, self.level, |value| T::deserialize(value))
            .map(Some)
    }

    #[inline(always)]
    fn size_hint(&self) -> Option<usize> {
        Some(*self.left)
    }
}

struct Nums<'de, const ID: u8, const N: usize>(&'de [[u8; N]]);

impl<'de, const ID: u8, const N: usize> de::SeqAccess<'de> for Nums<'de, ID, N> {
    type Error = Dropped;

    #[inline(always)]
    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> R<Option<T::Value>> {
        let Some((head, rest)) = self.0.split_first() else {
            return Ok(None);
        };
        self.0 = rest;
        let number = split_number(&mut &head[..], ID).ok_or(Dropped)?;
        seed.deserialize(NumberDeserializer::new(number)).map(Some)
    }

    #[inline(always)]
    fn next_element<T: Deserialize<'de>>(&mut self) -> R<Option<T>> {
        self.next_element_seed(PhantomData)
    }

    #[inline(always)]
    fn size_hint(&self) -> Option<usize> {
        Some(self.0.len())
    }
}

#[inline(always)]
fn visit_text<'de, V: Visitor<'de>>(text: StrRef<'de>, visitor: V) -> R<V::Value> {
    match text.to_str() {
        Ok(Cow::Borrowed(text)) => visitor.visit_borrowed_str(text),
        Ok(Cow::Owned(text)) => visit_decoded(text, visitor),
        Err(_) => Err(Dropped),
    }
}

#[cold]
#[inline(never)]
fn visit_decoded<'de, V: Visitor<'de>>(text: String, visitor: V) -> R<V::Value> {
    visitor.visit_string(text)
}

struct De<'r, 'de, const C: bool> {
    cur: &'r mut Cur<'de, C>,
    id: u8,
    level: u32,
}

impl<const C: bool> De<'_, '_, C> {
    #[cold]
    #[inline(always)]
    fn other<T>(self) -> R<T> {
        self.cur.fail()
    }

    #[inline(always)]
    fn number(self) -> R<NumberDeserializer<Dropped>> {
        let id = self.id;
        let cur = self.cur;
        let number = split_number(&mut cur.input, id).ok_or(Dropped)?;
        cur.bytes(size(id));
        Ok(NumberDeserializer::new(number))
    }
}

macro_rules! exact {
    ($($method:ident $visit:ident $id:ident $type:ty;)*) => {$(
        #[inline(always)]
        fn $method<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
            if self.id != $id {
                return converted(self, visitor, |value, visitor| value.$method(visitor));
            }
            let cur = self.cur;
            let value = <$type>::from_be_bytes(cur.take()?);
            cur.bytes(size_of::<$type>());
            visitor.$visit(value)
        }
    )*};
}

macro_rules! convert {
    ($($method:ident)*) => {$(
        #[inline]
        fn $method<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
            converted(self, visitor, |value, visitor| value.$method(visitor))
        }
    )*};
}

#[inline(always)]
fn converted<'de, V: Visitor<'de>, const C: bool>(
    value: De<'_, 'de, C>,
    visitor: V,
    visit: impl FnOnce(NumberDeserializer<Dropped>, V) -> R<V::Value>,
) -> R<V::Value> {
    let Some((number, rest)) = widened(value.cur.input, value.id) else {
        return value.other();
    };
    let id = value.id;
    let cur = value.cur;
    cur.input = rest;
    cur.bytes(size(id));
    visit(NumberDeserializer::new(number), visitor)
}

#[cold]
#[inline(never)]
fn widened(mut input: &[u8], id: u8) -> Option<(Number, &[u8])> {
    let number = split_number(&mut input, id)?;
    Some((number, input))
}

impl<'de, const C: bool> de::Deserializer<'de> for De<'_, 'de, C> {
    type Error = Dropped;

    fn is_human_readable(&self) -> bool {
        false
    }

    exact! {
        deserialize_i8 visit_i8 BYTE_ID i8;
        deserialize_i16 visit_i16 SHORT_ID i16;
        deserialize_i32 visit_i32 INT_ID i32;
        deserialize_i64 visit_i64 LONG_ID i64;
        deserialize_u8 visit_u8 BYTE_ID u8;
        deserialize_u16 visit_u16 SHORT_ID u16;
        deserialize_u32 visit_u32 INT_ID u32;
        deserialize_u64 visit_u64 LONG_ID u64;
    }

    convert!(deserialize_f64);

    #[inline(always)]
    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        if self.id != BYTE_ID {
            return converted(self, visitor, |value, visitor| {
                value.deserialize_bool(visitor)
            });
        }
        let cur = self.cur;
        let [value] = cur.take()?;
        cur.bytes(1);
        visitor.visit_bool(value != 0)
    }

    #[inline(always)]
    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        if self.id != FLOAT_ID {
            return converted(self, visitor, |value, visitor| {
                value.deserialize_f32(visitor)
            });
        }
        let cur = self.cur;
        let value = f32::from_be_bytes(cur.take()?);
        cur.bytes(4);
        visitor.visit_f32(if value == 0.0 { 0.0 } else { value })
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        let id = self.id;
        if matches!(id, BYTE_ID..=DOUBLE_ID) {
            return self.number()?.deserialize_any(visitor);
        }
        let cur = self.cur;
        match id {
            STRING_ID => visit_text(cur.text()?, visitor),
            COMPOUND_ID => cur.compound(self.level, &[], visitor),
            _ => De {
                cur,
                id,
                level: self.level,
            }
            .deserialize_seq(visitor),
        }
    }

    #[inline(always)]
    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        if self.id != STRING_ID {
            return self.other();
        }
        visit_text(self.cur.text()?, visitor)
    }

    #[inline(always)]
    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        self.deserialize_str(visitor)
    }

    #[inline(always)]
    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        let id = self.id;
        if id == LIST_ID {
            let cur = self.cur;
            return cur.list(self.level, visitor);
        }
        if !matches!(id, BYTE_ARRAY_ID | INT_ARRAY_ID | LONG_ARRAY_ID) {
            return self.other();
        }
        let payload = self.cur.array(size(id))?;
        let element = match id {
            BYTE_ARRAY_ID => BYTE_ID,
            INT_ARRAY_ID => INT_ID,
            _ => LONG_ID,
        };
        numbers(element, payload, visitor)
    }

    #[inline(always)]
    fn deserialize_tuple<V: Visitor<'de>>(self, _: usize, visitor: V) -> R<V::Value> {
        self.deserialize_seq(visitor)
    }

    #[inline(always)]
    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: usize,
        visitor: V,
    ) -> R<V::Value> {
        self.deserialize_seq(visitor)
    }

    #[inline(always)]
    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        if self.id != COMPOUND_ID {
            return self.other();
        }
        self.cur.compound(self.level, &[], visitor)
    }

    #[inline(always)]
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> R<V::Value> {
        if self.id != COMPOUND_ID {
            return self.other();
        }
        self.cur.compound(self.level, fields, visitor)
    }

    #[inline(always)]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        visitor.visit_some(self)
    }

    #[inline(always)]
    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        let id = self.id;
        self.cur.skip(id, self.level)?;
        visitor.visit_unit()
    }

    #[inline(always)]
    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        self.deserialize_ignored_any(visitor)
    }

    #[inline(always)]
    fn deserialize_unit_struct<V: Visitor<'de>>(self, _: &'static str, visitor: V) -> R<V::Value> {
        self.deserialize_ignored_any(visitor)
    }

    #[inline(always)]
    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        let id = self.id;
        if !matches!(id, BYTE_ARRAY_ID | INT_ARRAY_ID | LONG_ARRAY_ID) {
            return self.other();
        }
        visitor.visit_borrowed_bytes(self.cur.array(size(id))?)
    }

    #[inline(always)]
    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        self.deserialize_bytes(visitor)
    }

    #[inline(always)]
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> R<V::Value> {
        let id = self.id;
        let lent = match name {
            NBT_LIST_TAG if id != LIST_ID => return self.other(),
            NBT_LIST_TAG => true,
            NBT_COMPOUND_TAG
                if id == COMPOUND_ID
                    && matches!(self.cur.input, [BYTE_ID..=LONG_ARRAY_ID, 0, 0, ..]) =>
            {
                return self.other();
            }
            NBT_COMPOUND_TAG => id == COMPOUND_ID,
            _ => false,
        };
        if lent {
            let before = self.cur.input;
            self.cur.skip(id, self.level)?;
            let length = before.len() - self.cur.input.len();
            return visitor.visit_borrowed_bytes(before.get(..length).ok_or(Dropped)?);
        }
        if name != NBT_ARRAY_TAG {
            return visitor.visit_newtype_struct(self);
        }
        let (variant, element) = match id {
            BYTE_ARRAY_ID => (NBT_BYTE_ARRAY_TAG, BYTE_ID),
            INT_ARRAY_ID => (NBT_INT_ARRAY_TAG, INT_ID),
            LONG_ARRAY_ID => (NBT_LONG_ARRAY_TAG, LONG_ID),
            _ => return visitor.visit_newtype_struct(self),
        };
        let payload = self.cur.array(size(id))?;
        visitor.visit_enum(Array {
            variant,
            payload,
            element,
        })
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> R<V::Value> {
        match self.id {
            STRING_ID => visitor.visit_enum(text_key(self.cur.text()?)),
            COMPOUND_ID => self.cur.tagged(self.level, visitor),
            _ => self.other(),
        }
    }

    fn deserialize_i128<V: Visitor<'de>>(self, _: V) -> R<V::Value> {
        Err(Dropped)
    }

    fn deserialize_u128<V: Visitor<'de>>(self, _: V) -> R<V::Value> {
        Err(Dropped)
    }

    forward_to_deserialize_any! { char identifier }
}

struct Tagged<'r, 'de, const C: bool> {
    cur: &'r mut Cur<'de, C>,
    name: &'de [u8],
    id: u8,
    level: u32,
}

impl<'de, const C: bool> de::EnumAccess<'de> for Tagged<'_, 'de, C> {
    type Error = Dropped;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> R<(V::Value, Self)> {
        Ok((
            seed.deserialize(text_key(
                StrRef::read(&mut { self.name }).map_err(|_| Dropped)?,
            ))?,
            self,
        ))
    }
}

impl<'de, const C: bool> de::VariantAccess<'de> for Tagged<'_, 'de, C> {
    type Error = Dropped;

    fn unit_variant(self) -> R<()> {
        self.cur.fail()
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> R<T::Value> {
        self.cur
            .value(self.id, self.level, |value| seed.deserialize(value))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> R<V::Value> {
        self.cur.value(self.id, self.level, |value| {
            de::Deserializer::deserialize_seq(value, visitor)
        })
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> R<V::Value> {
        self.cur.value(self.id, self.level, |value| {
            de::Deserializer::deserialize_struct(value, "", fields, visitor)
        })
    }
}

struct Array<'de> {
    variant: &'static str,
    payload: &'de [u8],
    element: u8,
}

impl<'de> de::EnumAccess<'de> for Array<'de> {
    type Error = Dropped;
    type Variant = Self;

    #[inline(always)]
    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> R<(V::Value, Self)> {
        let name = seed.deserialize(field_key(self.variant))?;
        Ok((name, self))
    }
}

impl<'de> de::VariantAccess<'de> for Array<'de> {
    type Error = Dropped;

    #[inline(always)]
    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> R<T::Value> {
        seed.deserialize(Bytes {
            payload: self.payload,
            element: self.element,
        })
    }

    fn unit_variant(self) -> R<()> {
        Err(Dropped)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, _: V) -> R<V::Value> {
        Err(Dropped)
    }

    fn struct_variant<V: Visitor<'de>>(self, _: &'static [&'static str], _: V) -> R<V::Value> {
        Err(Dropped)
    }
}

struct Key<'de, const FIELD: bool> {
    field: &'static str,
    text: Option<StrRef<'de>>,
}

#[inline(always)]
fn text_key(text: StrRef<'_>) -> Key<'_, false> {
    Key {
        field: "",
        text: Some(text),
    }
}

#[inline(always)]
fn field_key(field: &'static str) -> Key<'static, true> {
    Key { field, text: None }
}

impl<'de, const FIELD: bool> Key<'de, FIELD> {
    #[inline(always)]
    fn visit<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        match self.text {
            Some(text) if !FIELD => visit_text(text, visitor),
            _ => visitor.visit_borrowed_str(self.field),
        }
    }
}

impl<'de, const FIELD: bool> de::Deserializer<'de> for Key<'de, FIELD> {
    type Error = Dropped;

    #[inline(always)]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        self.visit(visitor)
    }

    #[inline(always)]
    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        self.visit(visitor)
    }

    #[inline(always)]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        visitor.visit_some(self)
    }

    #[inline(always)]
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> R<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> R<V::Value> {
        visitor.visit_enum(self)
    }

    fn deserialize_char<V: Visitor<'de>>(self, _: V) -> R<V::Value> {
        Err(Dropped)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 str string bytes byte_buf unit
        unit_struct seq tuple tuple_struct map struct ignored_any
    }
}

impl<'de, const FIELD: bool> de::EnumAccess<'de> for Key<'de, FIELD> {
    type Error = Dropped;
    type Variant = Unit;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> R<(V::Value, Unit)> {
        Ok((seed.deserialize(self)?, Unit))
    }
}

struct Unit;

impl<'de> de::VariantAccess<'de> for Unit {
    type Error = Dropped;

    fn unit_variant(self) -> R<()> {
        Ok(())
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, _: T) -> R<T::Value> {
        Err(Dropped)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, _: V) -> R<V::Value> {
        Err(Dropped)
    }

    fn struct_variant<V: Visitor<'de>>(self, _: &'static [&'static str], _: V) -> R<V::Value> {
        Err(Dropped)
    }
}

struct Bytes<'de> {
    payload: &'de [u8],
    element: u8,
}

impl<'de> de::Deserializer<'de> for Bytes<'de> {
    type Error = Dropped;

    fn is_human_readable(&self) -> bool {
        false
    }

    #[inline(always)]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        visitor.visit_borrowed_bytes(self.payload)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> R<V::Value> {
        numbers(self.element, self.payload, visitor)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option
        unit unit_struct newtype_struct tuple tuple_struct map struct enum identifier
        ignored_any
    }
}

#[derive(Clone, Copy)]
struct Left {
    bytes: i64,
    tags: i64,
}

impl Left {
    #[inline(always)]
    fn of(budget: Budget) -> Self {
        let left = |amount| i64::try_from(amount).unwrap_or(i64::MAX);
        Self {
            bytes: left(budget.bytes),
            tags: left(budget.tags),
        }
    }

    #[inline(always)]
    fn over(&self) -> bool {
        (self.bytes | self.tags) < 0
    }
}

#[inline(always)]
fn short(input: &[u8]) -> Option<usize> {
    Some(u16::from_be_bytes(*input.first_chunk()?) as usize)
}

#[inline(always)]
fn long(input: &[u8]) -> Option<usize> {
    Some(u32::from_be_bytes(*input.first_chunk()?) as usize)
}

#[inline(always)]
fn skip_value<'a, const C: bool>(
    input: &'a [u8],
    id: u8,
    level: u32,
    left: &mut Left,
) -> Option<&'a [u8]> {
    match id {
        1..=6 => {
            if C {
                left.bytes -= size(id) as i64;
            }
            input.get(size(id)..)
        }
        8 => {
            let length = short(input)?;
            if C {
                left.bytes -= 2 * length as i64;
            }
            input.get(2 + length..)
        }
        7 | 11 | 12 => {
            let length = long(input)? * size(id);
            if C {
                left.bytes -= length as i64;
            }
            input.get(4 + length..)
        }
        9 => skip_list::<C>(input, level, left),
        10 => skip_compound::<C>(input, level, left),
        _ => None,
    }
}

#[inline(never)]
fn skip_compound<'a, const C: bool>(
    mut input: &'a [u8],
    level: u32,
    left: &mut Left,
) -> Option<&'a [u8]> {
    let mut level = level + 1;
    let floor = level;
    if level > MAX_DEPTH {
        return None;
    }
    loop {
        let Some(&[id, high, low]) = input.first_chunk::<3>() else {
            let (&id, rest) = input.split_first()?;
            if id != 0 {
                return None;
            }
            if C {
                left.bytes -= 1;
            }
            if level == floor {
                return Some(rest);
            }
            level -= 1;
            input = rest;
            continue;
        };
        if C {
            left.bytes -= 1;
        }
        if id == 0 {
            input = input.get(1..)?;
            if level == floor {
                return Some(input);
            }
            level -= 1;
            continue;
        }
        let key = usize::from(u16::from_be_bytes([high, low]));
        if C {
            left.bytes -= 2 * key as i64;
            left.tags -= 1;
        }
        if id <= 6 {
            if C {
                left.bytes -= size(id) as i64;
            }
            input = input.get(3 + key + size(id)..)?;
            continue;
        }
        let rest = input.get(3 + key..)?;
        input = match id {
            10 => {
                level += 1;
                if level > MAX_DEPTH {
                    return None;
                }
                rest
            }
            9 => skip_list::<C>(rest, level, left)?,
            _ => skip_value::<C>(rest, id, level, left)?,
        };
    }
}

#[inline(always)]
fn skip_list<'a, const C: bool>(input: &'a [u8], level: u32, left: &mut Left) -> Option<&'a [u8]> {
    let (&[element, a, b, c, d], mut rest) = input.split_first_chunk::<5>()?;
    let count = u32::from_be_bytes([a, b, c, d]) as usize;
    if level >= MAX_DEPTH {
        return None;
    }
    if C {
        left.bytes -= 5 + 4 * count as i64;
        left.tags -= count as i64;
    }
    if count == 0 {
        return Some(rest);
    }
    if element == 8 {
        for _ in 0..count {
            let length = short(rest)?;
            if C {
                left.bytes -= 2 * length as i64;
            }
            rest = rest.get(2 + length..)?;
        }
        return Some(rest);
    }
    if matches!(element, 1..=6) {
        let length = count * size(element);
        if C {
            left.bytes -= length as i64;
        }
        return rest.get(length..);
    }
    skip_elements::<C>(rest, element, count, level + 1, left)
}

#[inline(never)]
fn skip_elements<'a, const C: bool>(
    mut rest: &'a [u8],
    element: u8,
    count: usize,
    level: u32,
    left: &mut Left,
) -> Option<&'a [u8]> {
    if element == 0 || element > 12 || count > rest.len() {
        return None;
    }
    for _ in 0..count {
        rest = match element {
            10 => skip_compound::<C>(rest, level, left)?,
            9 => skip_list::<C>(rest, level, left)?,
            _ => skip_value::<C>(rest, element, level, left)?,
        };
    }
    Some(rest)
}
