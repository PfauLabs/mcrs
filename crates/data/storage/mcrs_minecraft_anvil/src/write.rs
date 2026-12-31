use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::Hash;
use std::marker::PhantomData;

use mcrs_minecraft_chunk::section::{Biomes, Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{PalettedContainer, SectionKind, VoxelId};
use mcrs_minecraft_core::VERSION;

use crate::chunk::{Chunk, PackedData, RawChunk, RawLight, RawPalettedContainer, RawSection};
use crate::chunk_error::ChunkError;
use crate::palette::{BlockStateList, PaletteLookup, Properties};
use crate::record::NoEntities;
use crate::structures::Structures;
use crate::ticks::FluidTicks;
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;

pub trait PaletteId: Copy {
    fn from_index(index: usize) -> Option<Self>;
    fn index(self) -> usize;
}

impl PaletteId for VoxelId {
    fn from_index(index: usize) -> Option<Self> {
        u16::try_from(index).ok().map(VoxelId)
    }

    fn index(self) -> usize {
        self.0 as usize
    }
}

impl PaletteId for u8 {
    fn from_index(index: usize) -> Option<Self> {
        u8::try_from(index).ok()
    }

    fn index(self) -> usize {
        self as usize
    }
}

pub struct PaletteNames<V> {
    names: Names,
    id: PhantomData<V>,
}

#[derive(Default)]
struct Names {
    ids: HashMap<Box<[u8]>, usize>,
    entries: BlockStateList,
    key: Vec<u8>,
}

impl<V> Default for PaletteNames<V> {
    fn default() -> Self {
        Self {
            names: Names::default(),
            id: PhantomData,
        }
    }
}

impl<V: PaletteId> PaletteNames<V> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn intern<'p>(
        &mut self,
        name: &str,
        properties: impl IntoIterator<Item = (&'p str, &'p str)>,
    ) -> Option<V> {
        let names = &mut self.names;
        let properties: Vec<(&str, &str)> = properties.into_iter().collect();
        names.key.clear();
        for text in std::iter::once(name).chain(properties.iter().flat_map(|&(k, v)| [k, v])) {
            names
                .key
                .extend_from_slice(&(text.len() as u32).to_le_bytes());
            names.key.extend_from_slice(text.as_bytes());
        }
        if let Some(&index) = names.ids.get(names.key.as_slice()) {
            return V::from_index(index);
        }
        let index = names.entries.len();
        let id = V::from_index(index)?;
        names.ids.insert(names.key.as_slice().into(), index);
        names.entries.push(name, properties);
        Some(id)
    }

    pub fn entry(&self, id: V) -> Option<(String, Vec<(String, String)>)> {
        self.names
            .entries
            .get(id.index())
            .map(|(name, properties)| {
                (
                    name.to_string(),
                    properties
                        .iter()
                        .map(|(k, v)| (k.to_string(), v.to_string()))
                        .collect(),
                )
            })
    }

    pub fn len(&self) -> usize {
        self.names.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn list(&self, ids: impl IntoIterator<Item = V>) -> Result<BlockStateList, V> {
        let mut list = BlockStateList::default();
        for id in ids {
            let Some((name, properties)) = self.names.entries.get(id.index()) else {
                return Err(id);
            };
            list.push(name, properties.iter());
        }
        Ok(list)
    }
}

impl<V: PaletteId> PaletteLookup<V> for PaletteNames<V> {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<V> {
        self.intern(name, properties.iter())
    }
}

pub fn write_chunk(
    chunk: &Chunk,
    min_section_y: i32,
    blocks: &PaletteNames<VoxelId>,
    biomes: &PaletteNames<u8>,
) -> Result<Vec<u8>, ChunkError> {
    let sections = chunk
        .sections
        .iter()
        .map(|section| {
            let y = section.y;
            Ok(RawSection {
                y,
                block_states: section
                    .block_states
                    .as_ref()
                    .map(|c| pack::<Blocks, _, _>(c, blocks, y, "block_states"))
                    .transpose()?,
                biomes: section
                    .biomes
                    .as_ref()
                    .map(|c| pack::<Biomes, _, _>(c, biomes, y, "biomes"))
                    .transpose()?,
                noise_biomes: section
                    .noise_biomes
                    .as_ref()
                    .map(|c| pack::<NoiseBiomes, _, _>(c, biomes, y, "noise_biomes"))
                    .transpose()?,
                block_light: section
                    .block_light
                    .as_ref()
                    .map(|l| RawLight(Cow::Borrowed(&*l.0))),
                sky_light: section
                    .sky_light
                    .as_ref()
                    .map(|l| RawLight(Cow::Borrowed(&*l.0))),
            })
        })
        .collect::<Result<_, ChunkError>>()?;
    let raw = RawChunk {
        data_version: VERSION.world_version,
        x_pos: chunk.pos.x,
        z_pos: chunk.pos.z,
        y_pos: min_section_y,
        status: Some(chunk.status),
        sections,
        heightmaps: chunk.heightmaps.clone(),
        is_light_on: chunk.is_light_on,
        block_entities: chunk.block_entities.clone(),
        inhabited_time: chunk.inhabited_time,
        last_update: chunk.last_update,
        retrogen: chunk.retrogen.clone(),
        entities: (chunk.status != ChunkStatus::Full).then_some(NoEntities),
        post_processing: chunk.post_processing.clone(),
        upgrade_data: chunk.upgrade_data.clone(),
        blending_data: chunk.blending_data.clone(),
        fluid_ticks: FluidTicks {
            ticks: Cow::Borrowed(&chunk.fluid_ticks),
        },
        block_ticks: crate::ticks::BlockTicks {
            ticks: Cow::Borrowed(&chunk.block_ticks),
        },
        structures: Structures {
            pos: chunk.pos,
            kept: Cow::Borrowed(&chunk.structures),
            dropped: Vec::new(),
        },
    };
    let mut out = Vec::new();
    mcrs_minecraft_nbt_serde::write_file(&raw, &mut out)?;
    Ok(out)
}

fn pack<K: SectionKind, V: PaletteId + Hash + Eq + Default, const DIM: usize>(
    container: &PalettedContainer<V, DIM>,
    names: &PaletteNames<V>,
    y: i8,
    field: &'static str,
) -> Result<RawPalettedContainer<'static, BlockStateList>, ChunkError> {
    const { assert!(DIM == K::SIZE) };
    let (listed, data) = match container {
        PalettedContainer::Homogeneous(value) => (names.list([*value]), None),
        PalettedContainer::Heterogeneous(data) => {
            let packed = K::storage_bits(data.entries().len())
                .map(|bits| PackedData::Words(data.packed_indices(bits)));
            (
                names.list(data.entries().iter().map(|entry| entry.value)),
                packed,
            )
        }
    };
    let palette = listed.map_err(|id| ChunkError::UnnamedPaletteId {
        y,
        field,
        id: id.index() as u16,
    })?;
    Ok(RawPalettedContainer { palette, data })
}
