use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::io::Write;

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use glam::DVec3;
use mcrs_minecraft_core::{Baked, Look, RelativeFlags};
use mcrs_minecraft_protocol::bytes::{BufMut, BytesMut};
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::wire::decode_whole;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};

use crate::records::seal;
use crate::translate_error::{MALFORMED, TranslateError};

pub const FACT_RECORD: i32 = i32::MIN;

pub const ENTITY_RECORD: i32 = FACT_RECORD + 1;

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

    pub(crate) fn receive(&mut self, changed: Option<T>) {
        if let Some(value) = changed {
            self.value = value;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teleport {
    pub id: VarInt,
    pub position: DVec3,
    pub look: Look,
    pub flags: RelativeFlags,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HolderId<'a> {
    pub registry: &'a str,
    pub key: &'a str,
    pub id: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HolderIds(Vec<u8>);

impl HolderIds {
    pub const EMPTY: &'static Self = &Self(Vec::new());

    pub fn iter(&self) -> impl Iterator<Item = HolderId<'_>> {
        let mut input = self.0.as_slice();
        let mut registry = "";
        core::iter::from_fn(move || {
            if input.is_empty() {
                return None;
            }
            let (named, key, VarInt(id)) = <(&str, &str, VarInt)>::decode(&mut input).ok()?;
            if !named.is_empty() {
                registry = named;
            }
            let id = u32::try_from(id).ok()?;
            Some(HolderId { registry, key, id })
        })
    }

    pub fn retain(
        &mut self,
        keep: impl FnMut(&HolderId<'_>) -> bool,
    ) -> Result<(), TranslateError> {
        let mut kept = Self::default();
        kept.extend(self.iter().filter(keep))?;
        *self = kept;
        Ok(())
    }

    pub fn extend<'h>(
        &mut self,
        holders: impl IntoIterator<Item = HolderId<'h>>,
    ) -> Result<(), TranslateError> {
        let last = self.iter().last();
        let mut last = last.map_or_else(String::new, |holder| holder.registry.to_owned());
        for HolderId { registry, key, id } in holders {
            let id = i32::try_from(id).map_err(|_| TranslateError::Internal)?;
            let named = if registry == last { "" } else { registry };
            (named, key, VarInt(id))
                .encode(&mut self.0)
                .map_err(|_| TranslateError::Internal)?;
            if !named.is_empty() {
                last.clear();
                last.push_str(named);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    length: usize,
    hash: u64,
}

impl Fingerprint {
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        hasher.write(bytes);
        Self {
            length: bytes.len(),
            hash: hasher.finish(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryKeys {
    pub registry: String,
    pub keys: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriterFacts {
    pub holder_ids: HolderIds,
    pub clock: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReaderFacts {
    pub(crate) keys: Option<Baked<Vec<RegistryKeys>>>,
    pub(crate) spectator: Option<bool>,
    pub(crate) teleport: Option<Option<Teleport>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Heights {
    pub(crate) min_y: Vec<Option<i32>>,
    pub(crate) height: Vec<Option<i32>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegistryFacts {
    pub(crate) heights: Baked<Heights>,
    pub biome_count: Option<usize>,
    pub synced: Baked<HashMap<i32, HashSet<String>>>,
    pub writer: Tracked<Baked<WriterFacts>>,
    pub keys: Tracked<Baked<Vec<RegistryKeys>>>,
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
        self.heights = Baked::new(Heights {
            min_y: int(MIN_Y)?,
            height: int(HEIGHT)?,
        });
        Ok(())
    }
}

impl Tracked<Baked<WriterFacts>> {
    pub fn read(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let facts = decode_whole(body).map_err(|_| TranslateError::Internal)?;
        self.value = Baked::new(facts);
        Ok(())
    }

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

impl Encode for WriterFacts {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_protocol::Result<()> {
        self.holder_ids.0.as_slice().encode(&mut w)?;
        VarInt(self.clock).encode(w)
    }
}

impl Decode<'_> for WriterFacts {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_protocol::Result<Self> {
        Ok(Self {
            holder_ids: HolderIds(<&[u8]>::decode(r)?.to_vec()),
            clock: VarInt::decode(r)?.0,
        })
    }
}
