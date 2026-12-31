use mcrs_minecraft_nbt::{COMPOUND_ID, END_ID, StrRef};
use serde::de::{self, DeserializeSeed, Visitor};
use std::marker::PhantomData;

use crate::walk_error::Refuse;
use crate::walk_reader::{Reader, split_number, visit_text, width};
use crate::walk_value::{Key, Payload, Scalar, Value, element};

pub(crate) struct Entries<'r, 'de, E> {
    reader: &'r mut Reader<'de, E>,
    value: u8,
    ended: bool,
    fields: &'static [&'static str],
    last: Vec<usize>,
}

impl<'r, 'de, E: Refuse> Entries<'r, 'de, E> {
    #[inline]
    pub(crate) fn new(reader: &'r mut Reader<'de, E>, fields: &'static [&'static str]) -> Self {
        let last = if reader.exact && !fields.is_empty() {
            last_places(*reader, fields)
        } else {
            Vec::new()
        };
        Self {
            reader,
            value: END_ID,
            ended: false,
            fields,
            last,
        }
    }

    #[inline(always)]
    fn key(&mut self) -> Result<Option<StrRef<'de>>, E> {
        loop {
            if self.ended {
                return Ok(None);
            }
            let at = self.reader.input.len();
            let [id] = self.reader.take()?;
            self.reader.bytes += 1;
            if id == END_ID {
                self.ended = true;
                return Ok(None);
            }
            let key = self.reader.text()?;
            self.reader.tags += 1;
            if !self.last.is_empty() && self.replaced(key, at) {
                self.reader.skip(id)?;
                continue;
            }
            self.value = id;
            return Ok(Some(key));
        }
    }

    #[cold]
    fn replaced(&self, key: StrRef<'_>, at: usize) -> bool {
        place_of(self.fields, key)
            .and_then(|field| self.last.get(field))
            .is_some_and(|&last| last != at)
    }

    #[inline]
    pub(crate) fn drain(&mut self) -> Result<(), E> {
        loop {
            if self.value != END_ID {
                let id = std::mem::replace(&mut self.value, END_ID);
                self.reader.skip(id)?;
            }
            if self.key()?.is_none() {
                return Ok(());
            }
        }
    }
}

fn place_of(fields: &[&str], key: StrRef<'_>) -> Option<usize> {
    fields.iter().position(|&field| key == *field)
}

#[cold]
#[inline(never)]
fn last_places<E: Refuse>(mut probe: Reader<'_, E>, fields: &[&str]) -> Vec<usize> {
    let mut last = vec![0; fields.len()];
    loop {
        let at = probe.input.len();
        let Ok([id]) = probe.take() else { break };
        if id == END_ID {
            break;
        }
        let Ok(key) = probe.text() else { break };
        if let Some(place) = place_of(fields, key).and_then(|field| last.get_mut(field)) {
            *place = at;
        }
        if probe.skip(id).is_err() {
            break;
        }
    }
    last
}

impl<'de, E: Refuse> de::MapAccess<'de> for Entries<'_, 'de, E> {
    type Error = E;

    #[inline]
    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, E> {
        if self.value != END_ID {
            let id = std::mem::replace(&mut self.value, END_ID);
            self.reader.skip(id)?;
        }
        match self.key()? {
            Some(key) => seed.deserialize(Key(key, PhantomData)).map(Some),
            None => Ok(None),
        }
    }

    #[inline]
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, E> {
        let id = std::mem::replace(&mut self.value, END_ID);
        if id == END_ID {
            return Err(E::mismatch());
        }
        element(self.reader, id, seed)
    }
}

pub(crate) struct Items<'r, 'de, E> {
    pub(crate) reader: &'r mut Reader<'de, E>,
    pub(crate) id: u8,
    pub(crate) left: usize,
}

impl<E: Refuse> Items<'_, '_, E> {
    #[inline]
    pub(crate) fn drain(&mut self) -> Result<(), E> {
        while self.left != 0 {
            self.left -= 1;
            self.reader.skip(self.id)?;
        }
        Ok(())
    }
}

impl<'de, E: Refuse> de::SeqAccess<'de> for Items<'_, 'de, E> {
    type Error = E;

    #[inline]
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, E> {
        let Some(left) = self.left.checked_sub(1) else {
            return Ok(None);
        };
        self.left = left;
        if self.id == COMPOUND_ID
            && let [_, 0, 0, ..] = self.reader.input
            && let Some(wrapped) = wrapped_entries(*self.reader)
        {
            return unwrap(self.reader, wrapped, seed).map(Some);
        }
        element(self.reader, self.id, seed).map(Some)
    }

    #[inline]
    fn size_hint(&self) -> Option<usize> {
        Some(self.left.min(self.reader.input.len()))
    }
}

#[cold]
#[inline(never)]
fn wrapped_entries<E: Refuse>(mut probe: Reader<'_, E>) -> Option<usize> {
    let mut entries = 0;
    loop {
        let [id] = probe.take().ok()?;
        if id == END_ID {
            return (entries != 0).then_some(entries);
        }
        if !probe.string().ok()?.as_bytes().is_empty() {
            return None;
        }
        probe.skip(id).ok()?;
        entries += 1;
    }
}

#[inline(never)]
fn unwrap<'de, T: DeserializeSeed<'de>, E: Refuse>(
    reader: &mut Reader<'de, E>,
    entries: usize,
    seed: T,
) -> Result<T::Value, E> {
    let mark = reader.mark();
    let value = (|| {
        reader.enter()?;
        for _ in 1..entries {
            let [id] = reader.take()?;
            reader.text()?;
            reader.bytes += 1;
            reader.tags += 1;
            reader.skip(id)?;
        }
        let [id] = reader.take()?;
        reader.text()?;
        reader.bytes += 1;
        reader.tags += 1;
        let value = element(reader, id, seed)?;
        let [_] = reader.take()?;
        reader.bytes += 1;
        reader.leave();
        Ok(value)
    })();
    if value.is_err() {
        reader.recover(mark, COMPOUND_ID);
    }
    value
}

pub(crate) struct Scalars<'de, const ID: u8, E> {
    rest: &'de [u8],
    error: PhantomData<E>,
}

impl<'de, const ID: u8, E> Scalars<'de, ID, E> {
    #[inline]
    pub(crate) fn new(rest: &'de [u8]) -> Self {
        Self {
            rest,
            error: PhantomData,
        }
    }
}

impl<'de, const ID: u8, E: Refuse> de::SeqAccess<'de> for Scalars<'de, ID, E> {
    type Error = E;

    #[inline(always)]
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, E> {
        match split_number(&mut self.rest, ID) {
            Some(number) => seed.deserialize(Scalar(number, PhantomData)).map(Some),
            None => Ok(None),
        }
    }

    #[inline]
    fn size_hint(&self) -> Option<usize> {
        Some(self.rest.len() / width(ID))
    }
}

pub(crate) enum Variant<'r, 'de, E> {
    Unit(StrRef<'de>, PhantomData<E>),
    Array {
        variant: &'static str,
        payload: Payload<'de, E>,
    },
    Entry {
        reader: &'r mut Reader<'de, E>,
        key: StrRef<'de>,
        id: u8,
    },
}

impl<'r, 'de, E: Refuse> Variant<'r, 'de, E> {
    pub(crate) fn read<V: Visitor<'de>>(
        reader: &'r mut Reader<'de, E>,
        visitor: V,
    ) -> Result<V::Value, E> {
        reader.enter()?;
        let entries = if reader.exact {
            same_key_entries(*reader)
        } else {
            1
        };
        for _ in 1..entries {
            let [id] = reader.take()?;
            reader.text()?;
            reader.bytes += 1;
            reader.tags += 1;
            reader.skip(id)?;
        }
        let [id] = reader.take()?;
        reader.bytes += 1;
        if id == END_ID {
            return Err(E::mismatch());
        }
        let key = reader.text()?;
        reader.tags += 1;
        reader.pending = id;
        let value = visitor.visit_enum(Variant::Entry {
            reader: &mut *reader,
            key,
            id,
        })?;
        reader.skip_pending()?;
        let [end] = reader.take()?;
        reader.bytes += 1;
        if end != END_ID {
            return Err(E::mismatch());
        }
        reader.leave();
        Ok(value)
    }
}

#[cold]
#[inline(never)]
fn same_key_entries<E: Refuse>(mut probe: Reader<'_, E>) -> usize {
    let mut first = None;
    let mut entries = 0;
    loop {
        let Ok([id]) = probe.take() else { return 1 };
        if id == END_ID {
            return entries.max(1);
        }
        let Ok(key) = probe.string() else { return 1 };
        if first.get_or_insert(key).as_bytes() != key.as_bytes() || probe.skip(id).is_err() {
            return 1;
        }
        entries += 1;
    }
}

impl<'de, E: Refuse> de::EnumAccess<'de> for Variant<'_, 'de, E> {
    type Error = E;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), E> {
        let name = match &self {
            Self::Unit(text, _) => seed.deserialize(Key(*text, PhantomData))?,
            Self::Array { variant, .. } => {
                seed.deserialize(de::value::BorrowedStrDeserializer::new(variant))?
            }
            Self::Entry { key, .. } => seed.deserialize(Key(*key, PhantomData))?,
        };
        Ok((name, self))
    }
}

impl<'de, E: Refuse> de::VariantAccess<'de> for Variant<'_, 'de, E> {
    type Error = E;

    fn unit_variant(self) -> Result<(), E> {
        match self {
            Self::Unit(text, _) => visit_text(text, de::IgnoredAny).map(drop),
            _ => Err(E::mismatch()),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, E> {
        match self {
            Self::Array { payload, .. } => seed.deserialize(payload),
            Self::Entry { reader, id, .. } => seed.deserialize(Value { reader, id }),
            Self::Unit(..) => Err(E::mismatch()),
        }
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, E> {
        match self {
            Self::Entry { reader, id, .. } => {
                de::Deserializer::deserialize_seq(Value { reader, id }, visitor)
            }
            _ => Err(E::mismatch()),
        }
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, E> {
        match self {
            Self::Entry { reader, id, .. } => {
                de::Deserializer::deserialize_struct(Value { reader, id }, "", fields, visitor)
            }
            _ => Err(E::mismatch()),
        }
    }
}
