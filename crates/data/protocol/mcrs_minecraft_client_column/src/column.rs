use glam::IVec3;
use mcrs_minecraft_block_entity::{SignTexts, SignUpdate};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::section::Biomes;
use mcrs_minecraft_chunk::{LightStorage, PalettedContainer, SectionKind, VoxelId};
use mcrs_minecraft_protocol_clientbound::chunk::{
    ChunkData, ChunkDataBlockEntity, LightChunk, LightData,
};
use mcrs_minecraft_protocol_clientbound::light_codec::{ColumnLight, RowLight, unpack_light_data};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};

use crate::column_decode_error::ColumnDecodeError;
use crate::section::{AIR, Section, StoredBlocks};
use crate::section_light::SectionLight;
use crate::section_light_change::SectionLightChange;
use crate::unlit_column_light::UnlitColumnLight;
use mcrs_minecraft_volume::ColumnLayout;

pub(crate) const OPEN_SKY: u8 = 0x0f;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SectionSlot {
    Filled,
    Held,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignEntity {
    pub pos: BlockPos,
    pub texts: SignTexts,
}

#[derive(Clone)]
pub struct Column {
    min_section_y: i32,
    sections: Vec<Section>,
    light: Vec<Option<Box<[u8; LocalPos::COUNT]>>>,
    signs: Vec<SignEntity>,
}

impl Column {
    pub fn unlit(min_section_y: i32, sections: Vec<Section>) -> Column {
        let light = (0..sections.len() + 2).map(|_| None).collect();
        Column {
            min_section_y,
            sections,
            light,
            signs: Vec::new(),
        }
    }

    pub fn arrives_unlit(&self, mode: UnlitColumnLight) -> bool {
        match mode {
            UnlitColumnLight::Off => false,
            UnlitColumnLight::Block => !self
                .light
                .iter()
                .flatten()
                .any(|row| row.iter().any(|cell| cell >> 4 != 0)),
            UnlitColumnLight::BlockAndSky => self.light.iter().all(Option::is_none),
        }
    }

    #[must_use]
    pub fn with_signs(mut self, signs: Vec<SignEntity>) -> Column {
        self.signs = signs;
        self
    }

    #[must_use]
    pub fn with_chunk_signs(self, at: ColumnPos, entries: &[ChunkDataBlockEntity<'_>]) -> Column {
        let origin = IVec3::new(at.x, 0, at.z) * SectionPos::SIZE as i32;
        let signs = entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.kind,
                    BlockEntityType::Sign | BlockEntityType::HangingSign
                )
            })
            .filter_map(|entry| {
                let packed = entry.packed_xz as u8;
                let pos = BlockPos::new(
                    origin.x + i32::from(packed >> 4),
                    i32::from(entry.y),
                    origin.z + i32::from(packed & 15),
                );
                let texts = SignTexts::from_compound(&entry.data).ok()?;
                Some(SignEntity { pos, texts })
            })
            .collect();
        self.with_signs(signs)
    }

    pub fn signs(&self) -> impl Iterator<Item = &SignEntity> {
        self.signs.iter()
    }

    pub fn decode(
        data: &ChunkData<'_>,
        light: LightData<'_>,
        layout: ColumnLayout,
        block_state_count: usize,
        biome_count: usize,
    ) -> Result<Column, ColumnDecodeError> {
        let sections = data
            .sections(
                layout.sections().get() as usize,
                block_state_count,
                biome_count,
            )
            .map_err(ColumnDecodeError::Sections)?
            .into_iter()
            .map(|section| {
                let biomes = biome_ids(&section.biomes, biome_count)?;
                if section.blocks == PalettedContainer::Homogeneous(VoxelId::from(AIR)) {
                    return Ok(Section {
                        biomes,
                        blocks: None,
                    });
                }
                let state =
                    |id: VoxelId| BlockStateId::checked(id.0, block_state_count).unwrap_or(AIR);
                let mut cells = Box::new([AIR; LocalPos::COUNT]);
                expand(&section.blocks, cells.as_mut_slice(), state);
                let states = match &section.blocks {
                    PalettedContainer::Homogeneous(id) => vec![state(*id)],
                    PalettedContainer::Heterogeneous(data) => data
                        .entries()
                        .iter()
                        .map(|entry| state(entry.value))
                        .collect(),
                };
                Ok(Section {
                    biomes,
                    blocks: Some(StoredBlocks { cells, states }),
                })
            })
            .collect::<Result<_, ColumnDecodeError>>()?;

        let mut column = Column::unlit(layout.min_section_y(), sections);
        let light = unpack_light_data(light, (layout.sections().get() as usize).saturating_add(2))
            .map_err(ColumnDecodeError::Light)?;
        column.relight(&light);
        Ok(column)
    }

    pub fn relight(&mut self, update: &ColumnLight) -> Vec<i32> {
        let min_section_y = self.min_section_y;
        let mut touched = Vec::new();
        for (index, (row, [sky, block])) in self.light.iter_mut().zip(update.rows()).enumerate() {
            let out = if let Some(out) = row {
                out
            } else {
                if !matches!(sky, RowLight::Filled(_)) && !matches!(block, RowLight::Filled(_)) {
                    continue;
                }
                row.insert(Box::new([0u8; LocalPos::COUNT]))
            };
            if matches!(sky, RowLight::Unchanged) && matches!(block, RowLight::Unchanged) {
                continue;
            }
            apply_layer(sky, out, 0);
            apply_layer(block, out, 4);
            touched.push(min_section_y + index as i32 - 1);
        }
        touched
    }

    pub fn stored_blocks(&self, sy: i32) -> Option<&StoredBlocks> {
        self.section(sy)?.blocks.as_ref()
    }

    pub fn light_row(&self, sy: i32) -> Option<usize> {
        usize::try_from(sy - self.min_section_y + 1).ok()
    }

    pub fn block_state(&self, sy: i32, cell: usize) -> Option<BlockStateId> {
        let index = usize::try_from(sy - self.min_section_y).ok()?;
        match &self.sections.get(index)?.blocks {
            Some(blocks) => blocks.cells.get(cell).copied(),
            None => Some(AIR),
        }
    }

    pub fn set_block_state(
        &mut self,
        sy: i32,
        cell: usize,
        state: BlockStateId,
    ) -> Option<SectionSlot> {
        let index = usize::try_from(sy - self.min_section_y).ok()?;
        let section = self.sections.get_mut(index)?;
        let filled = if section.blocks.is_none() {
            SectionSlot::Filled
        } else {
            SectionSlot::Held
        };
        let blocks = section.blocks.get_or_insert_with(|| StoredBlocks {
            cells: Box::new([AIR; LocalPos::COUNT]),
            states: vec![AIR],
        });
        *blocks.cells.get_mut(cell)? = state;
        if !blocks.states.contains(&state) {
            blocks.states.push(state);
        }
        Some(filled)
    }

    pub fn holds_section(&self, sy: i32) -> bool {
        usize::try_from(sy - self.min_section_y).is_ok_and(|index| index < self.sections.len())
    }

    pub fn has_sign(&self, at: BlockPos) -> bool {
        self.signs.iter().any(|sign| sign.pos == at)
    }

    pub fn set_sign(&mut self, at: BlockPos, update: SignUpdate) {
        match self.signs.iter_mut().find(|sign| sign.pos == at) {
            Some(sign) => sign.texts = update.applied_to(std::mem::take(&mut sign.texts)),
            None => self.signs.push(SignEntity {
                pos: at,
                texts: update.applied_to(SignTexts::default()),
            }),
        }
    }

    pub fn remove_sign(&mut self, at: BlockPos) {
        self.signs.retain(|sign| sign.pos != at);
    }

    pub fn section_light(&self, sy: i32) -> Option<SectionLight> {
        let row = self.light.get(self.light_row(sy)?)?;
        let Some(cells) = row else {
            return Some(SectionLight::default());
        };
        let mut layer = Box::new([0u8; LocalPos::COUNT]);
        for (out, cell) in layer.iter_mut().zip(cells.iter()) {
            *out = cell & 0x0f;
        }
        let sky = LightStorage::from_field(&layer);
        for (out, cell) in layer.iter_mut().zip(cells.iter()) {
            *out = cell >> 4;
        }
        Some(SectionLight {
            sky,
            block: LightStorage::from_field(&layer),
        })
    }

    pub fn set_section_light(&mut self, sy: i32, light: SectionLightChange) -> bool {
        let Some(index) = self.light_row(sy) else {
            return false;
        };
        let Some(row) = self.light.get_mut(index) else {
            return false;
        };
        let cells = row.get_or_insert_with(|| Box::new([0u8; LocalPos::COUNT]));
        let mut layer = Box::new([0u8; LocalPos::COUNT]);
        for (storage, shift) in [(light.sky, 0), (light.block, 4)] {
            let Some(storage) = storage else { continue };
            storage.write_field(&mut layer);
            let keep = !(0x0f << shift);
            for (cell, value) in cells.iter_mut().zip(layer.iter()) {
                *cell = (*cell & keep) | (value << shift);
            }
        }
        true
    }

    #[inline]
    pub fn section(&self, sy: i32) -> Option<&Section> {
        let index = usize::try_from(sy - self.min_section_y).ok()?;
        self.sections.get(index)
    }

    pub fn sections(&self) -> impl Iterator<Item = (i32, &Section)> {
        self.sections
            .iter()
            .enumerate()
            .map(|(index, section)| (self.min_section_y + index as i32, section))
    }

    #[inline]
    pub fn light(&self, sy: i32, cell: usize) -> u8 {
        let row = sy - self.min_section_y + 1;
        if row < 0 {
            return 0;
        }
        match self.light.get(row as usize) {
            Some(Some(light)) => light.get(cell).copied().unwrap_or(0),
            Some(None) => 0,
            None => OPEN_SKY,
        }
    }
}

fn expand<const DIM: usize>(
    container: &PalettedContainer<VoxelId, DIM>,
    out: &mut [BlockStateId],
    id: impl Fn(VoxelId) -> BlockStateId,
) {
    let mut cells = out.iter_mut();
    container.for_each(|value| {
        if let Some(cell) = cells.next() {
            *cell = id(value);
        }
    });
}

fn apply_layer(row: RowLight<'_>, out: &mut [u8; LocalPos::COUNT], shift: u32) {
    match row {
        RowLight::Unchanged => {}
        RowLight::Empty => {
            let keep = !(0x0f << shift);
            for byte in out.iter_mut() {
                *byte &= keep;
            }
        }
        RowLight::Filled(chunk) => write_nibbles(chunk, out, shift),
    }
}

fn write_nibbles(source: &LightChunk, out: &mut [u8; LocalPos::COUNT], shift: u32) {
    let keep = !(0x0f << shift);
    let (pairs, _) = out.as_chunks_mut::<2>();
    for ([low, high], byte) in pairs.iter_mut().zip(&source.0) {
        *low = (*low & keep) | ((byte & 0x0f) << shift);
        *high = (*high & keep) | ((byte >> 4) << shift);
    }
}

fn biome_ids(
    sent: &PalettedContainer<u8, { Biomes::SIZE }>,
    biome_count: usize,
) -> Result<PalettedContainer<u8, { Biomes::SIZE }>, ColumnDecodeError> {
    let local = |number: u8| -> Result<u8, ColumnDecodeError> {
        if usize::from(number) < biome_count {
            Ok(number)
        } else {
            Err(ColumnDecodeError::UnknownBiome(number))
        }
    };
    match sent {
        PalettedContainer::Homogeneous(number) => {
            Ok(PalettedContainer::Homogeneous(local(*number)?))
        }
        PalettedContainer::Heterogeneous(_) => {
            let mut cube = Box::new([[[0u8; Biomes::SIZE]; Biomes::SIZE]; Biomes::SIZE]);
            let mut slots = cube.as_flattened_mut().as_flattened_mut().iter_mut();
            let mut refused = Ok(());
            sent.for_each(|number| match (slots.next(), local(number)) {
                (Some(slot), Ok(id)) => *slot = id,
                (None, Ok(_)) => {}
                (_, Err(error)) => refused = Err(error),
            });
            refused?;
            Ok(PalettedContainer::from_cube(cube))
        }
    }
}
