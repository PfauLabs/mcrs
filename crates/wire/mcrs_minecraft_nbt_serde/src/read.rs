use std::io::{self, Read};
use std::marker::PhantomData;

use flate2::read::GzDecoder;
use mcrs_minecraft_nbt::{Budget, COMPOUND_ID, END_ID, ReadError, StrRef};
use serde::de::{Deserialize, DeserializeOwned, DeserializeSeed, Deserializer};

use crate::error::Error;
use crate::{exact, single_pass};

pub const DEFAULT_INFLATE_LIMIT: usize = 104_857_600;

pub fn from_network<'de, T: Deserialize<'de>>(
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<T, Error> {
    read(Root::Network, input, budget)
}

pub fn from_network_seed<'de, S: DeserializeSeed<'de>>(
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, Error> {
    exactly(Root::Network, seed, input, budget)
}

pub fn from_file<'de, T: Deserialize<'de>>(
    mut input: &'de [u8],
    budget: &mut Budget,
) -> Result<T, Error> {
    read(Root::File, &mut input, budget)
}

pub fn from_file_seed<'de, S: DeserializeSeed<'de>>(
    seed: S,
    mut input: &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, Error> {
    exactly(Root::File, seed, &mut input, budget)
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
    read_in_place(Root::Network, input, budget, place)
}

pub fn from_file_in_place<'de, T: Deserialize<'de> + Default>(
    mut input: &'de [u8],
    budget: &mut Budget,
    place: &mut T,
) -> Result<(), Error> {
    read_in_place(Root::File, &mut input, budget, place)
}

#[inline]
fn read_in_place<'de, T: Deserialize<'de> + Default>(
    root: Root,
    input: &mut &'de [u8],
    budget: &mut Budget,
    place: &mut T,
) -> Result<(), Error> {
    if in_one_pass(root, InPlace(place), input, budget).is_none() {
        *place = T::default();
        *place = exactly(root, PhantomData::<T>, input, budget)?;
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
fn read<'de, T: Deserialize<'de>>(
    root: Root,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<T, Error> {
    match in_one_pass(root, PhantomData::<T>, input, budget) {
        Some(value) => Ok(value),
        None => exactly(root, PhantomData::<T>, input, budget),
    }
}

#[derive(Clone, Copy)]
enum Root {
    Network,
    File,
}

#[inline(always)]
fn in_one_pass<'de, S: DeserializeSeed<'de>>(
    root: Root,
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Option<S::Value> {
    let (&id, mut rest) = input.split_first()?;
    if let Root::File = root {
        if id != COMPOUND_ID {
            return None;
        }
        StrRef::read(&mut rest).ok()?;
    }
    let (value, rest, left) = if *budget == Budget::unlimited() {
        single_pass::read::<S, false>(id, seed, rest, *budget)?
    } else {
        single_pass::read::<S, true>(id, seed, rest, *budget)?
    };
    *input = rest;
    *budget = left;
    Some(value)
}

#[cold]
#[inline(never)]
fn exactly<'de, S: DeserializeSeed<'de>>(
    root: Root,
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, Error> {
    let mut reader = exact::Reader::new(input, *budget);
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
    let value = reader.root(id, seed)?;
    reader.finish(input, budget)?;
    Ok(value)
}

#[inline(always)]
pub(crate) fn item<'de, T: Deserialize<'de>>(
    id: u8,
    input: &'de [u8],
) -> Result<(T, &'de [u8]), Error> {
    match single_pass::item(id, input) {
        Some(item) => Ok(item),
        None => exact::item(id, input),
    }
}
