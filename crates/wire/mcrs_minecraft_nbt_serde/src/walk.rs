use std::marker::PhantomData;

use mcrs_minecraft_nbt::{Budget, END_ID, ReadError};
use serde::de::{Deserialize, DeserializeSeed};

use crate::walk_error::{Dropped, Refuse, WalkError};
use crate::walk_reader::Reader;
use crate::walk_value::Value;

pub fn walk_from<'de, T: Deserialize<'de>>(
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<T, WalkError> {
    let mut reader = Reader::<Dropped>::new(input, *budget, false);
    if let Ok(value) = read(PhantomData::<T>, &mut reader)
        && !reader.dirty()
        && reader.commit(input, budget)
    {
        return Ok(value);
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
    let mut reader = Reader::<WalkError>::new(input, *budget, true);
    let value = read(seed, &mut reader);
    if let Some(error) = reader.broken() {
        return Err(WalkError::read(error));
    }
    let value = value?;
    if !reader.commit(input, budget) {
        return Err(WalkError::read(ReadError::Budget));
    }
    Ok(value)
}

#[inline]
fn read<'de, S: DeserializeSeed<'de>, E: Refuse>(
    seed: S,
    reader: &mut Reader<'de, E>,
) -> Result<S::Value, E> {
    let [id] = reader.take()?;
    if id == END_ID {
        return Err(reader.fail(ReadError::EndRoot));
    }
    reader.pending = id;
    let value = seed.deserialize(Value { reader, id })?;
    reader.skip_pending()?;
    Ok(value)
}
