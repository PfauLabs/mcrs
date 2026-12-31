use mcrs_minecraft_core::VERSION;
use mcrs_voxel::{BlockPos, ColumnPos, LocalPos};
use std::borrow::Cow;
use std::hash::Hash;

use mcrs_minecraft_chunk::section::{Biomes, Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{PalettedContainer, RemapError, SectionKind, SectionNibbles, VoxelId};
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt_serde::{ArrayKind, ArrayVisitor, List};
use serde::de::{self, IgnoredAny};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::chunk_error::ChunkError;
use crate::palette::{PaletteEntry, PaletteLookup};
use crate::record::{BlendingData, Heightmaps, NoEntities, UpgradeData};
use crate::retrogen::{RetroGen, Words};
use crate::structures::{ChunkStructures, DroppedStructure, Structures};
use crate::ticks::{BlockTicks, FluidTicks, SavedBlockTick, SavedFluidTick};
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_resource::ResourceLocation;

pub const LIGHT_BYTES: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub y: i8,
    pub block_states: Option<PalettedContainer<VoxelId, { Blocks::SIZE }>>,
    pub biomes: Option<PalettedContainer<u8, { Biomes::SIZE }>>,
    pub noise_biomes: Option<PalettedContainer<u8, { NoiseBiomes::SIZE }>>,
    pub block_light: Option<SectionNibbles>,
    pub sky_light: Option<SectionNibbles>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub pos: ColumnPos,
    pub status: ChunkStatus,
    pub is_light_on: bool,
    pub inhabited_time: i64,
    pub last_update: i64,
    pub heightmaps: Heightmaps,
    pub block_entities: Vec<NbtCompound>,
    pub retrogen: Option<RetroGen>,
    pub post_processing: Vec<Vec<i16>>,
    pub upgrade_data: UpgradeData,
    pub blending_data: Option<BlendingData>,
    pub sections: Vec<Section>,
    pub fluid_ticks: Vec<SavedFluidTick>,
    pub block_ticks: Vec<SavedBlockTick>,
    pub structures: ChunkStructures,
    pub decode_report: ChunkDecodeReport,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkDecodeReport {
    pub dropped_structures: Vec<DroppedStructure>,
}

impl ChunkDecodeReport {
    pub fn is_clean(&self) -> bool {
        self.dropped_structures.is_empty()
    }
}

impl Chunk {
    pub fn set_block(&mut self, pos: BlockPos, state: VoxelId) -> Result<VoxelId, ChunkError> {
        let [x, y, z] = pos.to_array();
        if ColumnPos::from(pos) != self.pos {
            return Err(ChunkError::BlockOutsideChunk {
                x,
                y,
                z,
                chunk_x: self.pos.x,
                chunk_z: self.pos.z,
            });
        }
        let section_y = y >> 4;
        let states = self
            .sections
            .iter_mut()
            .find(|section| i32::from(section.y) == section_y)
            .and_then(|section| section.block_states.as_mut())
            .ok_or(ChunkError::NoBlockStates {
                x: self.pos.x,
                z: self.pos.z,
                section_y,
            })?;
        let previous = states.set_local(LocalPos::new(x as u8, y as u8, z as u8), state);
        if previous != state {
            self.is_light_on = false;
            self.heightmaps = Heightmaps::default();
            for section in &mut self.sections {
                section.block_light = None;
                section.sky_light = None;
            }
        }
        Ok(previous)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawPalettedContainer<'a, P> {
    pub(crate) palette: P,
    #[serde(
        borrow,
        default,
        deserialize_with = "packed_data",
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) data: Option<PackedData<'a>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawSection<'a, P> {
    #[serde(rename = "Y", default)]
    pub(crate) y: i8,
    #[serde(borrow, skip_serializing_if = "Option::is_none")]
    pub(crate) block_states: Option<RawPalettedContainer<'a, P>>,
    #[serde(borrow, skip_serializing_if = "Option::is_none")]
    pub(crate) biomes: Option<RawPalettedContainer<'a, P>>,
    #[serde(borrow, skip_serializing_if = "Option::is_none")]
    pub(crate) noise_biomes: Option<RawPalettedContainer<'a, P>>,
    #[serde(
        rename = "BlockLight",
        borrow,
        default,
        deserialize_with = "light_bytes",
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) block_light: Option<RawLight<'a>>,
    #[serde(
        rename = "SkyLight",
        borrow,
        default,
        deserialize_with = "light_bytes",
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) sky_light: Option<RawLight<'a>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawChunk<'a, P> {
    #[serde(rename = "DataVersion")]
    pub(crate) data_version: i32,
    #[serde(rename = "xPos", default)]
    pub(crate) x_pos: i32,
    #[serde(rename = "zPos", default)]
    pub(crate) z_pos: i32,
    #[serde(rename = "yPos", default)]
    pub(crate) y_pos: i32,
    #[serde(default)]
    pub(crate) status: Option<ChunkStatus>,
    #[serde(rename = "LastUpdate", default)]
    pub(crate) last_update: i64,
    #[serde(rename = "InhabitedTime", default)]
    pub(crate) inhabited_time: i64,
    #[serde(
        rename = "isLightOn",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub(crate) is_light_on: bool,
    #[serde(borrow, default)]
    pub(crate) sections: Vec<RawSection<'a, P>>,
    #[serde(default)]
    pub(crate) block_entities: Vec<NbtCompound>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) entities: Option<NoEntities>,
    #[serde(rename = "Heightmaps", default)]
    pub(crate) heightmaps: Heightmaps,
    #[serde(default)]
    pub(crate) fluid_ticks: FluidTicks<'a>,
    #[serde(default)]
    pub(crate) block_ticks: BlockTicks<'a>,
    #[serde(rename = "PostProcessing", default)]
    pub(crate) post_processing: Vec<Vec<i16>>,
    #[serde(default)]
    pub(crate) structures: Structures<'a>,
    #[serde(
        rename = "UpgradeData",
        default,
        skip_serializing_if = "UpgradeData::is_empty"
    )]
    pub(crate) upgrade_data: UpgradeData,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) blending_data: Option<BlendingData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) retrogen: Option<RetroGen>,
}

#[derive(Deserialize)]
struct RawChunkVersion {
    #[serde(rename = "DataVersion", default)]
    data_version: Option<i32>,
}

fn wrong_version(nbt: &[u8]) -> Option<ChunkError> {
    let raw: RawChunkVersion =
        mcrs_minecraft_nbt_serde::from_file(nbt, &mut Budget::unlimited()).ok()?;
    match raw.data_version {
        None => Some(ChunkError::MissingDataVersion {
            expected: VERSION.world_version,
        }),
        Some(found) if found != VERSION.world_version => Some(ChunkError::DataVersion {
            found,
            expected: VERSION.world_version,
        }),
        Some(_) => None,
    }
}

pub fn parse(
    nbt: &[u8],
    blocks: &mut impl PaletteLookup<VoxelId>,
    biomes: &mut impl PaletteLookup<u8>,
    is_structure: impl Fn(ResourceLocation<'_>) -> bool,
) -> Result<Chunk, ChunkError> {
    parse_column(nbt, blocks, biomes, is_structure)?.ok_or(ChunkError::MissingStatus)
}

pub fn parse_in_slot(
    slot: ColumnPos,
    nbt: &[u8],
    blocks: &mut impl PaletteLookup<VoxelId>,
    biomes: &mut impl PaletteLookup<u8>,
    is_structure: impl Fn(ResourceLocation<'_>) -> bool,
) -> Result<Option<Chunk>, ChunkError> {
    match parse_column(nbt, blocks, biomes, is_structure)? {
        Some(chunk) if chunk.pos != slot => Err(ChunkError::WrongPosition {
            slot_x: slot.x,
            slot_z: slot.z,
            x: chunk.pos.x,
            z: chunk.pos.z,
        }),
        chunk => Ok(chunk),
    }
}

fn parse_column(
    nbt: &[u8],
    blocks: &mut impl PaletteLookup<VoxelId>,
    biomes: &mut impl PaletteLookup<u8>,
    is_structure: impl Fn(ResourceLocation<'_>) -> bool,
) -> Result<Option<Chunk>, ChunkError> {
    let raw: RawChunk<'_, ReadPalette<'_>> =
        match mcrs_minecraft_nbt_serde::from_file(nbt, &mut Budget::unlimited()) {
            Ok(raw) => raw,
            Err(err) => {
                return Err(wrong_version(nbt).unwrap_or_else(|| err.into_error().into()));
            }
        };
    if raw.data_version != VERSION.world_version {
        return Err(ChunkError::DataVersion {
            found: raw.data_version,
            expected: VERSION.world_version,
        });
    }
    let Some(status) = raw.status else {
        return Ok(None);
    };
    let keeps_noise_biomes = status != ChunkStatus::Full;
    let pos = ColumnPos::new(raw.x_pos, raw.z_pos);
    let fluid_ticks = raw.fluid_ticks.within(pos);
    let block_ticks = raw.block_ticks.within(pos);
    let (structures, dropped_structures) = raw.structures.within(pos, is_structure);
    let mut scratch = Scratch::default();
    Ok(Some(Chunk {
        pos,
        status,
        is_light_on: raw.is_light_on,
        inhabited_time: raw.inhabited_time,
        last_update: raw.last_update,
        heightmaps: raw.heightmaps,
        block_entities: raw.block_entities,
        retrogen: raw.retrogen,
        post_processing: raw.post_processing,
        upgrade_data: raw.upgrade_data,
        blending_data: raw.blending_data,
        fluid_ticks,
        block_ticks,
        structures,
        decode_report: ChunkDecodeReport { dropped_structures },
        sections: raw
            .sections
            .into_iter()
            .map(|section| parse_section(section, keeps_noise_biomes, blocks, biomes, &mut scratch))
            .collect::<Result<_, _>>()?,
    }))
}

type ReadPalette<'a> = List<'a, PaletteEntry<'a>>;

#[derive(Default)]
struct Scratch {
    words: Vec<i64>,
    blocks: Vec<VoxelId>,
    biomes: Vec<u8>,
}

fn parse_section(
    raw: RawSection<'_, ReadPalette<'_>>,
    keeps_noise_biomes: bool,
    blocks: &mut impl PaletteLookup<VoxelId>,
    biomes: &mut impl PaletteLookup<u8>,
    scratch: &mut Scratch,
) -> Result<Section, ChunkError> {
    let words = &mut scratch.words;
    let y = raw.y;
    Ok(Section {
        y,
        block_states: raw
            .block_states
            .map(|c| {
                unpack::<Blocks, _, _>(c, blocks, words, &mut scratch.blocks, y, "block_states")
            })
            .transpose()?,
        biomes: raw
            .biomes
            .map(|c| unpack::<Biomes, _, _>(c, biomes, words, &mut scratch.biomes, y, "biomes"))
            .transpose()?,
        noise_biomes: raw
            .noise_biomes
            .map(|c| {
                unpack::<NoiseBiomes, _, _>(
                    c,
                    biomes,
                    words,
                    &mut scratch.biomes,
                    y,
                    "noise_biomes",
                )
            })
            .transpose()?
            .filter(|_| keeps_noise_biomes),
        block_light: raw
            .block_light
            .map(|bytes| light(&bytes.0, y, "BlockLight"))
            .transpose()?,
        sky_light: raw
            .sky_light
            .map(|bytes| light(&bytes.0, y, "SkyLight"))
            .transpose()?,
    })
}

fn unpack<K: SectionKind, V: Hash + Eq + Copy + Default, const DIM: usize>(
    raw: RawPalettedContainer<'_, ReadPalette<'_>>,
    lookup: &mut impl PaletteLookup<V>,
    words: &mut Vec<i64>,
    entries: &mut Vec<V>,
    y: i8,
    field: &'static str,
) -> Result<PalettedContainer<V, DIM>, ChunkError> {
    const { assert!(DIM == K::SIZE) };
    let len = raw.palette.len();
    let mut palette = raw.palette.iter().map(|entry| resolve(&entry, lookup));
    let Some(first) = palette.next() else {
        return Err(ChunkError::EmptyPalette { y, field });
    };
    if len > u16::MAX as usize + 1 {
        return Err(ChunkError::PaletteTooLarge {
            y,
            field,
            len,
            max: u16::MAX as usize + 1,
        });
    }
    let Some(bits) = K::storage_bits(len) else {
        if raw.data.is_some() {
            return Err(ChunkError::UnexpectedData { y, field });
        }
        return Ok(PalettedContainer::Homogeneous(first?));
    };

    let Some(data) = raw.data else {
        return Err(ChunkError::MissingData {
            y,
            field,
            bits: bits.get(),
        });
    };
    entries.clear();
    entries.push(first?);
    for entry in palette {
        entries.push(entry?);
    }
    let words = match &data {
        PackedData::Words(words) => words,
        PackedData::Longs(longs) => {
            words.clear();
            words.extend(longs.iter().map(|&long| i64::from_be_bytes(long)));
            words.as_slice()
        }
    };
    PalettedContainer::from_indices(bits, words, entries).map_err(|e| match e {
        RemapError::DataLength(e) => ChunkError::DataLength {
            y,
            field,
            found: e.found,
            expected: e.expected,
            bits: bits.get(),
        },
        RemapError::PaletteIndex(index) => ChunkError::PaletteIndex {
            y,
            field,
            index,
            len,
        },
        RemapError::Width(bits) => ChunkError::PaletteWidth { y, field, bits },
    })
}

fn resolve<V>(
    entry: &PaletteEntry<'_>,
    lookup: &mut impl PaletteLookup<V>,
) -> Result<V, ChunkError> {
    lookup
        .resolve(&entry.name, entry.properties())
        .ok_or_else(|| ChunkError::UnknownPaletteEntry {
            name: entry.name.to_string(),
        })
}

pub(crate) enum PackedData<'a> {
    Longs(&'a [[u8; 8]]),
    Words(Box<[i64]>),
}

impl Serialize for PackedData<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            PackedData::Longs(longs) => {
                let words: Vec<i64> = longs.iter().map(|&w| i64::from_be_bytes(w)).collect();
                mcrs_minecraft_nbt_serde::nbt_long_array(words, serializer)
            }
            PackedData::Words(words) => {
                mcrs_minecraft_nbt_serde::nbt_long_array(&**words, serializer)
            }
        }
    }
}

fn packed_data<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<PackedData<'de>>, D::Error> {
    struct Storage;

    impl<'de> ArrayVisitor<'de> for Storage {
        type Value = Option<PackedData<'de>>;

        fn visit_array<E>(self, kind: ArrayKind, payload: &[u8]) -> Result<Self::Value, E> {
            let words = match kind {
                ArrayKind::Long => payload
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|&word| i64::from_be_bytes(word))
                    .collect(),
                ArrayKind::Int => payload
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&word| i64::from(i32::from_be_bytes(word)))
                    .collect(),
                ArrayKind::Byte => payload.iter().map(|&byte| i64::from(byte as i8)).collect(),
            };
            Ok(Some(PackedData::Words(words)))
        }

        fn visit_borrowed_array<E: de::Error>(
            self,
            kind: ArrayKind,
            payload: &'de [u8],
        ) -> Result<Self::Value, E> {
            match kind {
                ArrayKind::Long => Ok(Some(PackedData::Longs(payload.as_chunks().0))),
                _ => self.visit_array(kind, payload),
            }
        }

        fn visit_other<D: Deserializer<'de>>(self, value: D) -> Result<Self::Value, D::Error> {
            let words = Words::deserialize(value)?.0;
            Ok(words.map(|words| PackedData::Words(words.into_boxed_slice())))
        }
    }

    mcrs_minecraft_nbt_serde::nbt_array(deserializer, Storage)
}

pub(crate) struct RawLight<'a>(pub(crate) Cow<'a, [u8]>);

impl Serialize for RawLight<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        mcrs_minecraft_nbt_serde::nbt_byte_array(&*self.0, serializer)
    }
}

fn light_bytes<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<RawLight<'de>>, D::Error> {
    struct Bytes;

    impl<'de> ArrayVisitor<'de> for Bytes {
        type Value = Option<RawLight<'de>>;

        fn visit_array<E>(self, kind: ArrayKind, payload: &[u8]) -> Result<Self::Value, E> {
            Ok((kind == ArrayKind::Byte).then(|| RawLight(payload.to_vec().into())))
        }

        fn visit_borrowed_array<E>(
            self,
            kind: ArrayKind,
            payload: &'de [u8],
        ) -> Result<Self::Value, E> {
            Ok((kind == ArrayKind::Byte).then_some(RawLight(Cow::Borrowed(payload))))
        }

        fn visit_other<D: Deserializer<'de>>(self, value: D) -> Result<Self::Value, D::Error> {
            IgnoredAny::deserialize(value)?;
            Ok(None)
        }
    }

    mcrs_minecraft_nbt_serde::nbt_array(deserializer, Bytes)
}

fn light(bytes: &[u8], y: i8, field: &'static str) -> Result<SectionNibbles, ChunkError> {
    let nibbles: &[u8; LIGHT_BYTES] = bytes.try_into().map_err(|_| ChunkError::LightLength {
        y,
        field,
        found: bytes.len(),
    })?;
    Ok(SectionNibbles(Box::new(*nibbles)))
}
