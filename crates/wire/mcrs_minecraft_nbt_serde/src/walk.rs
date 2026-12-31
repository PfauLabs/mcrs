use std::marker::PhantomData;

use mcrs_minecraft_nbt::{Budget, END_ID, ReadError};
use serde::de::{Deserialize, DeserializeSeed};

use crate::walk_error::{Refusal, WalkError};
use crate::walk_reader::Reader;
use crate::walk_value::Value;

pub fn walk_from<'de, T: Deserialize<'de>>(
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<T, WalkError> {
    let mut reader = Reader::new(input, *budget, false);
    let value = read(PhantomData::<T>, &mut reader);
    if value.is_ok() && !reader.dirty() || reader.broken().is_some() {
        return reader.finish(value, input, budget);
    }
    exact(PhantomData::<T>, input, budget)
}

pub fn walk_from_seed<'de, S: DeserializeSeed<'de>>(
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, WalkError> {
    exact(seed, input, budget)
}

#[cold]
#[inline(never)]
fn exact<'de, S: DeserializeSeed<'de>>(
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, WalkError> {
    let mut reader = Reader::new(input, *budget, true);
    let value = read(seed, &mut reader);
    reader.finish(value, input, budget)
}

#[inline]
fn read<'de, S: DeserializeSeed<'de>>(
    seed: S,
    reader: &mut Reader<'de>,
) -> Result<S::Value, WalkError> {
    let [id] = reader.take()?;
    if id == END_ID {
        return Err(WalkError::Refused(Refusal::Read(ReadError::EndRoot)));
    }
    reader.pending = id;
    let value = seed.deserialize(Value { reader, id })?;
    reader.skip_pending()?;
    Ok(value)
}
