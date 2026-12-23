use std::ops::Range;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Query;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_chunk::{BlockLight, SkyLight};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_section::{
    BlockEntity, BlockEntityPos, ColumnSections, SectionBlockEntities, SectionIndex, SectionLookup,
    SectionStage,
};
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, MotionHeightmap, NoLeavesHeightmap, SolidHeightmap, SurfaceHeightmap,
};
use mcrs_voxel::SectionPos;

use crate::stored_column::{ColumnRecord, ColumnStructures, CustomBlockEntity, RawBlockEntities};

type ColumnContent = (
    &'static ColumnSections,
    Option<(
        &'static SurfaceHeightmap,
        &'static SolidHeightmap,
        &'static MotionHeightmap,
        &'static NoLeavesHeightmap,
    )>,
    Option<&'static ColumnStructures>,
    Option<&'static ColumnRecord>,
);

type SectionContent = (
    &'static SectionStage,
    &'static SectionPos,
    &'static InDimension,
    &'static BiomePalette,
    Option<&'static BlockLight>,
    Option<&'static SkyLight>,
    Option<&'static SectionBlockEntities>,
    Option<&'static RawBlockEntities>,
);

#[derive(SystemParam)]
pub struct ColumnSnapshots<'w, 's> {
    columns: Query<'w, 's, ColumnContent>,
    sections: Query<'w, 's, SectionContent>,
    section_indices: Query<'w, 's, &'static SectionIndex>,
    block_entities: Query<'w, 's, &'static BlockEntity>,
    custom_block_entities: Query<'w, 's, (&'static BlockEntityPos, &'static CustomBlockEntity)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Light {
    Keep,
    Drop,
}

impl ColumnSnapshots<'_, '_> {
    pub fn take(&self, column: Entity) -> Option<StoredColumn> {
        self.snapshot(column, Light::Keep)
    }

    pub(crate) fn take_unlit(&self, column: Entity) -> Option<StoredColumn> {
        self.snapshot(column, Light::Drop)
    }

    fn snapshot(&self, column: Entity, light: Light) -> Option<StoredColumn> {
        let (column_sections, heightmaps, structures, record) = self.columns.get(column).ok()?;
        let (surface, solid, motion, no_leaves) = heightmaps?;
        let mut stored = StoredColumn::new(
            mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus::Full,
            column_sections.min_section_y,
            ColumnHeightmapSet {
                surface: surface.clone(),
                solid: solid.clone(),
                motion: motion.clone(),
                no_leaves: no_leaves.clone(),
            },
        );
        stored.inhabited_time = record.map_or(0, |record| record.inhabited_time);
        stored.last_update = record.map_or(0, |record| record.last_update);
        stored.sections = Vec::with_capacity(column_sections.sections.len());
        stored.retrogen = record.and_then(|record| record.retrogen.clone());
        stored.post_processing = record
            .map(|record| record.post_processing.clone())
            .unwrap_or_default();
        stored.upgrade_data = record
            .map(|record| record.upgrade_data.clone())
            .unwrap_or_default();
        stored.blending_data = record.and_then(|record| record.blending_data.clone());
        stored.structures = structures
            .map(|structures| structures.0.clone())
            .unwrap_or_default();
        for lookup in column_sections.iter() {
            let SectionLookup::Loaded(section) = lookup else {
                return None;
            };
            let (stage, &pos, &InDimension(dim), biomes, block_light, sky_light, held, raw) =
                self.sections.get(section).ok()?;
            if *stage != SectionStage::Loaded {
                return None;
            }
            let blocks = self.section_indices.get(dim).ok()?.blocks(pos)?;
            stored.sections.push(StoredSection::new(
                blocks.clone(),
                biomes.clone(),
                block_light.filter(|_| light == Light::Keep).cloned(),
                sky_light.filter(|_| light == Light::Keep).cloned(),
            ));
            if let Some(held) = held {
                for &entity in held.iter() {
                    if let Ok(BlockEntity(entry)) = self.block_entities.get(entity) {
                        stored.block_entities.push(entry.clone());
                    }
                    if let Ok((pos, custom)) = self.custom_block_entities.get(entity) {
                        let mut compound = custom.data.clone();
                        compound.put_string("id", custom.id.clone());
                        compound.put_int("x", pos.0.x);
                        compound.put_int("y", pos.0.y);
                        compound.put_int("z", pos.0.z);
                        stored.unknown_block_entities.push(compound);
                    }
                }
            }
            if let Some(raw) = raw {
                stored.unknown_block_entities.extend(raw.0.iter().cloned());
            }
        }
        Some(stored)
    }
}

pub(crate) fn section_rows(column_sections: &ColumnSections) -> Option<Range<i32>> {
    let min_y = column_sections.min_section_y;
    let end = i32::try_from(column_sections.sections.len())
        .ok()?
        .checked_add(min_y)?;
    Some(min_y..end)
}
