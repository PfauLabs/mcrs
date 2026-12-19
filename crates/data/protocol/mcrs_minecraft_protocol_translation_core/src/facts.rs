use std::io::Write;

use alloc::string::String;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::{Decode, Encode, Error, VarInt};

use crate::translate_error::TranslateError;

pub const FACT_RECORD: i32 = i32::MIN;

const LENGTH: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct Versioned<T> {
    value: T,
    version: u32,
    published: u32,
}

impl<T> Versioned<T> {
    #[must_use]
    pub fn get(&self) -> &T {
        &self.value
    }

    pub fn edit(&mut self) -> &mut T {
        self.version = self.version.wrapping_add(1);
        &mut self.value
    }

    #[must_use]
    pub fn is_published(&self) -> bool {
        self.published == self.version
    }

    fn unpublished(&mut self) -> Option<&T> {
        if self.published == self.version {
            return None;
        }
        self.published = self.version;
        Some(&self.value)
    }

    fn replace(&mut self, value: T) {
        self.value = value;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HolderId {
    pub registry: String,
    pub key: String,
    pub id: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryKeys {
    pub registry: String,
    pub keys: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriterFacts {
    pub holder_ids: Vec<HolderId>,
    pub clock: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReaderFacts {
    pub registry_keys: Vec<RegistryKeys>,
}

impl Versioned<WriterFacts> {
    pub fn publish(&mut self, records: &mut BytesMut) -> Result<(), TranslateError> {
        let Some(facts) = self.unpublished() else {
            return Ok(());
        };
        let start = records.len();
        records.put_u32(0);
        let written = VarInt(FACT_RECORD)
            .encode((&mut *records).writer())
            .and_then(|()| facts.encode((&mut *records).writer()))
            .map_err(|_| TranslateError::Internal)
            .and_then(|()| seal(records, start));
        if written.is_err() {
            records.truncate(start);
        }
        written
    }

    pub fn read(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        self.replace(decoded(body)?);
        Ok(())
    }
}

impl Versioned<ReaderFacts> {
    pub fn take(&mut self) -> Option<Result<Bytes, TranslateError>> {
        let facts = self.unpublished()?;
        let mut out = BytesMut::new();
        Some(
            facts
                .encode((&mut out).writer())
                .map(|()| out.freeze())
                .map_err(|_| TranslateError::Internal),
        )
    }

    pub fn read(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        self.replace(decoded(body)?);
        Ok(())
    }
}

fn decoded<T: for<'a> Decode<'a>>(body: &[u8]) -> Result<T, TranslateError> {
    let mut input = body;
    let value = T::decode(&mut input).map_err(|_| TranslateError::Internal)?;
    if !input.is_empty() {
        return Err(TranslateError::Internal);
    }
    Ok(value)
}

fn seal(records: &mut BytesMut, start: usize) -> Result<(), TranslateError> {
    let (length, packet) = records
        .get_mut(start..)
        .and_then(|record| record.split_first_chunk_mut::<LENGTH>())
        .ok_or(TranslateError::Internal)?;
    *length = u32::try_from(packet.len())
        .map_err(|_| TranslateError::Internal)?
        .to_be_bytes();
    Ok(())
}

const HOLDER_ID_RANGE: &str = "a holder id is out of the VarInt range";

fn id(value: u32) -> mcrs_minecraft_protocol::Result<VarInt> {
    i32::try_from(value)
        .map(VarInt)
        .map_err(|_| Error::invalid(HOLDER_ID_RANGE))
}

impl Encode for HolderId {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_protocol::Result<()> {
        self.registry.encode(&mut w)?;
        self.key.encode(&mut w)?;
        id(self.id)?.encode(w)
    }
}

impl Decode<'_> for HolderId {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_protocol::Result<Self> {
        let registry = String::decode(r)?;
        let key = String::decode(r)?;
        let id =
            u32::try_from(VarInt::decode(r)?.0).map_err(|_| Error::invalid(HOLDER_ID_RANGE))?;
        Ok(Self { registry, key, id })
    }
}

impl Encode for RegistryKeys {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_protocol::Result<()> {
        self.registry.encode(&mut w)?;
        self.keys.encode(w)
    }
}

impl Decode<'_> for RegistryKeys {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_protocol::Result<Self> {
        Ok(Self {
            registry: String::decode(r)?,
            keys: Vec::decode(r)?,
        })
    }
}

impl Encode for WriterFacts {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_protocol::Result<()> {
        self.holder_ids.encode(&mut w)?;
        VarInt(self.clock).encode(w)
    }
}

impl Decode<'_> for WriterFacts {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_protocol::Result<Self> {
        Ok(Self {
            holder_ids: Vec::decode(r)?,
            clock: VarInt::decode(r)?.0,
        })
    }
}

impl Encode for ReaderFacts {
    fn encode(&self, w: impl Write) -> mcrs_minecraft_protocol::Result<()> {
        self.registry_keys.encode(w)
    }
}

impl Decode<'_> for ReaderFacts {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_protocol::Result<Self> {
        Ok(Self {
            registry_keys: Vec::decode(r)?,
        })
    }
}
