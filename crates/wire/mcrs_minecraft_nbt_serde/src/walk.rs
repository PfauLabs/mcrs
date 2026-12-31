use std::io::{self, Read};
use std::marker::PhantomData;

use flate2::read::GzDecoder;
use mcrs_minecraft_nbt::{Budget, COMPOUND_ID, END_ID, Kind, ReadError};
use serde::de::{Deserialize, DeserializeOwned, DeserializeSeed};

use crate::error::{Dropped, Error, Refuse};
use crate::walk_reader::Reader;
use crate::walk_value::Value;

pub const DEFAULT_INFLATE_LIMIT: usize = 104_857_600;

#[derive(Clone, Copy)]
enum Root {
    Network,
    File,
}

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

#[inline]
fn walk<'de, T: Deserialize<'de>>(
    root: Root,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<T, Error> {
    let mut reader = Reader::<Dropped>::new(input, *budget, false);
    if let Ok(value) = read(root, PhantomData::<T>, &mut reader)
        && !reader.dirty()
        && reader.commit(input, budget)
    {
        return Ok(value);
    }
    exact(root, PhantomData::<T>, input, budget)
}

#[cold]
#[inline(never)]
fn exact<'de, S: DeserializeSeed<'de>>(
    root: Root,
    seed: S,
    input: &mut &'de [u8],
    budget: &mut Budget,
) -> Result<S::Value, Error> {
    let mut reader = Reader::<Error>::new(input, *budget, true);
    let value = read(root, seed, &mut reader);
    if let Some(error) = reader.broken() {
        return Err(Error::read(error));
    }
    let value = value?;
    if !reader.commit(input, budget) {
        return Err(Error::read(ReadError::Budget));
    }
    Ok(value)
}

#[inline]
fn read<'de, S: DeserializeSeed<'de>, E: Refuse>(
    root: Root,
    seed: S,
    reader: &mut Reader<'de, E>,
) -> Result<S::Value, E> {
    let [id] = reader.take()?;
    if id == END_ID {
        return Err(reader.fail(ReadError::EndRoot));
    }
    if let Root::File = root {
        if id != COMPOUND_ID {
            let error = Kind::from_id(id).map_or(ReadError::UnknownKind(id), ReadError::RootKind);
            return Err(reader.fail(error));
        }
        reader.string()?;
    }
    reader.pending = id;
    let value = seed.deserialize(Value { reader, id })?;
    reader.skip_pending()?;
    Ok(value)
}
