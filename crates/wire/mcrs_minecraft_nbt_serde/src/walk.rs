use std::io::{self, Read};
use std::marker::PhantomData;

use flate2::read::GzDecoder;
use mcrs_minecraft_nbt::{Budget, COMPOUND_ID, END_ID, ReadError};
use serde::de::{Deserialize, DeserializeOwned, DeserializeSeed, Deserializer};

use crate::error::Error;
use crate::fast_reader;
use crate::walk_reader::{Reader, Root};
use crate::walk_value::Value;

pub const DEFAULT_INFLATE_LIMIT: usize = 104_857_600;

pub fn from_network<'de, T: Deserialize<'de>>(
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<T, Error> {
    walk(Root::Network, input, budget)
}

pub fn from_network_seed<'de, S: DeserializeSeed<'de>>(
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, Error> {
    exact(Root::Network, seed, input, budget)
}

pub fn from_file<'de, T: Deserialize<'de>>(
    mut input: &'de [u8],
    budget: &mut Budget,
) -> Result<T, Error> {
    walk(Root::File, &mut input, budget)
}

pub fn from_file_seed<'de, S: DeserializeSeed<'de>>(
    seed: S,
    mut input: &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, Error> {
    exact(Root::File, seed, &mut input, budget)
}

pub fn from_stream<T: DeserializeOwned>(
    mut stream: impl Read,
    limit: usize,
    budget: &mut Budget,
) -> Result<T, Error> {
    let mut bytes = Vec::new();
    stream
        .by_ref()
        .take(limit as u64)
        .read_to_end(&mut bytes)
        .map_err(Error::stream)?;
    let beyond = io::copy(&mut stream.take(1), &mut io::sink()).map_err(Error::stream)?;
    if beyond != 0 {
        return Err(Error::past_limit(limit));
    }
    from_file(&bytes, budget)
}

pub fn from_gzip<T: DeserializeOwned>(
    input: impl Read,
    limit: usize,
    budget: &mut Budget,
) -> Result<T, Error> {
    from_stream(GzDecoder::new(input), limit, budget)
}

pub fn from_network_in_place<'de, T: Deserialize<'de> + Default>(
    input: &mut &'de [u8],
    budget: &mut Budget,
    place: &mut T,
) -> Result<(), Error> {
    walk_in_place(Root::Network, input, budget, place)
}

pub fn from_file_in_place<'de, T: Deserialize<'de> + Default>(
    mut input: &'de [u8],
    budget: &mut Budget,
    place: &mut T,
) -> Result<(), Error> {
    walk_in_place(Root::File, &mut input, budget, place)
}

#[inline]
fn walk_in_place<'de, T: Deserialize<'de> + Default>(
    root: Root,
    input: &mut &'de [u8],
    budget: &mut Budget,
    place: &mut T,
) -> Result<(), Error> {
    if fast(root, InPlace(place), input, budget).is_none() {
        *place = T::default();
        *place = exact(root, PhantomData::<T>, input, budget)?;
    }
    Ok(())
}

struct InPlace<'p, T>(&'p mut T);

impl<'de, T: Deserialize<'de>> DeserializeSeed<'de> for InPlace<'_, T> {
    type Value = ();

    #[inline(always)]
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        T::deserialize_in_place(deserializer, self.0)
    }
}

#[inline]
fn walk<'de, T: Deserialize<'de>>(
    root: Root,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<T, Error> {
    match fast(root, PhantomData::<T>, input, budget) {
        Some(value) => Ok(value),
        None => exact(root, PhantomData::<T>, input, budget),
    }
}

#[inline(always)]
fn fast<'de, S: DeserializeSeed<'de>>(
    root: Root,
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Option<S::Value> {
    let (value, rest, left) = if *budget == Budget::unlimited() {
        fast_reader::read::<S, false>(root, seed, input, *budget)?
    } else {
        fast_reader::read::<S, true>(root, seed, input, *budget)?
    };
    *input = rest;
    *budget = left;
    Some(value)
}

#[cold]
#[inline(never)]
fn exact<'de, S: DeserializeSeed<'de>>(
    root: Root,
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, Error> {
    let mut reader = Reader::new(input, *budget);
    let value = read(root, seed, &mut reader)?;
    if let Some(error) = reader.broken() {
        return Err(Error::read(error));
    }
    if !reader.commit(input, budget) {
        return Err(Error::read(ReadError::Budget));
    }
    Ok(value)
}

#[inline(always)]
pub(crate) fn item<'de, T: Deserialize<'de>>(
    id: u8,
    input: &'de [u8],
) -> Result<(T, &'de [u8]), Error> {
    match fast_reader::item(id, input) {
        Some(item) => Ok(item),
        None => exact_item(id, input),
    }
}

#[cold]
#[inline(never)]
fn exact_item<'de, T: Deserialize<'de>>(id: u8, input: &'de [u8]) -> Result<(T, &'de [u8]), Error> {
    let mut reader = Reader::new(input, Budget::unlimited());
    let value = read_value(id, PhantomData::<T>, &mut reader)?;
    match reader.broken() {
        Some(error) => Err(Error::read(error)),
        None => Ok((value, reader.input)),
    }
}

#[inline]
fn read<'de, S: DeserializeSeed<'de>>(
    root: Root,
    seed: S,
    reader: &mut Reader<'de>,
) -> Result<S::Value, Error> {
    let [id] = reader.take()?;
    if id == END_ID {
        return Err(reader.fail(ReadError::EndRoot));
    }
    if let Root::File = root {
        if id != COMPOUND_ID {
            return Err(Error::root_kind(id));
        }
        reader.string()?;
    }
    read_value(id, seed, reader)
}

#[inline]
fn read_value<'de, S: DeserializeSeed<'de>>(
    id: u8,
    seed: S,
    reader: &mut Reader<'de>,
) -> Result<S::Value, Error> {
    reader.pending = id;
    let value = seed.deserialize(Value { reader, id })?;
    reader.skip_pending()?;
    Ok(value)
}
