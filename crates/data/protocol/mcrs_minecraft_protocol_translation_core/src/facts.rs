use std::collections::{HashMap, HashSet};
use std::io::Write;

use alloc::string::String;
use alloc::vec::Vec;

use glam::DVec3;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_protocol::bytes::{BufMut, BytesMut};
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::{Decode, Encode, Error, VarInt};

use crate::records::seal;
use crate::translate_error::{MALFORMED, TranslateError};

pub const FACT_RECORD: i32 = i32::MIN;

const DIMENSION_TYPE: &str = "minecraft:dimension_type";
const MIN_Y: &str = "min_y";
const HEIGHT: &str = "height";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tracked<T> {
    value: T,
    version: u32,
    published: u32,
}

impl<T> Tracked<T> {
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

    pub(crate) fn unpublished(&mut self) -> Option<&T> {
        if self.is_published() {
            return None;
        }
        self.published = self.version;
        Some(&self.value)
    }
}

impl<T: for<'a> Decode<'a>> Tracked<T> {
    pub fn read(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let mut input = body;
        self.value = T::decode(&mut input).map_err(|_| TranslateError::Internal)?;
        finish(input)
    }

    pub(crate) fn decode_changed(&mut self, input: &mut &[u8]) -> Result<(), TranslateError> {
        if let Some(value) = Option::decode(input).map_err(|_| TranslateError::Internal)? {
            self.value = value;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teleport {
    pub id: VarInt,
    pub position: DVec3,
    pub look: Look,
    pub flags: RelativeFlags,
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
pub struct RegistryFacts {
    pub min_y: Vec<Option<i32>>,
    pub height: Vec<Option<i32>>,
    pub biome_count: Option<usize>,
    pub synced: HashMap<i32, HashSet<String>>,
    pub writer: Tracked<WriterFacts>,
    pub keys: Tracked<Vec<RegistryKeys>>,
}

impl RegistryFacts {
    pub fn read_dimension_types(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let mut name = body;
        if <&str>::decode(&mut name).map_err(|_| MALFORMED)? != DIMENSION_TYPE {
            return Ok(());
        }
        let mut input = body;
        let data = ClientboundRegistryData::decode(&mut input).map_err(|_| MALFORMED)?;
        let int = |key| {
            data.entries
                .iter()
                .map(|entry| {
                    let tag = entry.data.as_deref().ok_or(MALFORMED)?;
                    Ok(NbtTag::extract_compound(tag).and_then(|body| body.get_int(key)))
                })
                .collect::<Result<_, TranslateError>>()
        };
        self.min_y = int(MIN_Y)?;
        self.height = int(HEIGHT)?;
        Ok(())
    }
}

impl Tracked<WriterFacts> {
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
            .and_then(|()| seal(records.get_mut(start..).ok_or(TranslateError::Internal)?));
        if written.is_err() {
            records.truncate(start);
        }
        written
    }
}

pub(crate) fn finish(input: &[u8]) -> Result<(), TranslateError> {
    if input.is_empty() {
        Ok(())
    } else {
        Err(TranslateError::Internal)
    }
}

const HOLDER_ID_RANGE: &str = "a holder id is out of the VarInt range";

fn id(value: u32) -> mcrs_minecraft_protocol::Result<VarInt> {
    i32::try_from(value)
        .map(VarInt)
        .map_err(|_| Error::invalid(HOLDER_ID_RANGE))
}

impl Encode for Teleport {
    fn encode(&self, w: impl Write) -> mcrs_minecraft_protocol::Result<()> {
        (self.id, self.position, self.look, self.flags).encode(w)
    }
}

impl Decode<'_> for Teleport {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_protocol::Result<Self> {
        let (id, position, look, flags) = Decode::decode(r)?;
        Ok(Self {
            id,
            position,
            look,
            flags,
        })
    }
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
