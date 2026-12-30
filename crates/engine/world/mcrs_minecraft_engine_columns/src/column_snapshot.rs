use std::ops::Range;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Query;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_chunk::{BlockLight, SkyLight};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_section::{
    BlockEntity, ColumnSections, SectionBlockEntities, SectionIndex, SectionLookup, SectionStage,
};
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, MotionHeightmap, NoLeavesHeightmap, SolidHeightmap, SurfaceHeightmap,
};
use mcrs_voxel::SectionPos;

use crate::stored_column::{ColumnRecord, ColumnStructures, RawBlockEntities, SavedLight};

type ColumnContent = (
    &'static ColumnSections,
    Option<(
        &'static SurfaceHeightmap,
        &'static SolidHeightmap,
        &'static MotionHeightmap,
        &'static NoLeavesHeightmap,
    )>,
    Option<&'static ColumnRecord>,
);

type SavedFacts = (
    &'static ColumnSections,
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
pub struct ClientColumns<'w, 's> {
    columns: Query<'w, 's, ColumnContent>,
    sections: Query<'w, 's, SectionContent>,
    section_indices: Query<'w, 's, &'static SectionIndex>,
    block_entities: Query<'w, 's, &'static BlockEntity>,
}

#[derive(SystemParam)]
pub(crate) struct SavedColumns<'w, 's> {
    content: ClientColumns<'w, 's>,
    facts: Query<'w, 's, SavedFacts>,
    light: Query<'w, 's, &'static SavedLight>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Light {
    Keep,
    Drop,
}

impl ClientColumns<'_, '_> {
    pub fn take(&self, column: Entity) -> Option<StoredColumn> {
        self.snapshot(column, Light::Keep)
    }

    pub(crate) fn take_unlit(&self, column: Entity) -> Option<StoredColumn> {
        self.snapshot(column, Light::Drop)
    }

    fn snapshot(&self, column: Entity, light: Light) -> Option<StoredColumn> {
        let (column_sections, heightmaps, record) = self.columns.get(column).ok()?;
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
        stored.sections = Vec::with_capacity(column_sections.sections.len());
        stored.block_entities = record
            .map(|record| record.unplaced_block_entities.clone())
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
            stored.block_entities.extend(
                held.into_iter()
                    .flat_map(|held| held.iter())
                    .filter_map(|entity| self.block_entities.get(*entity).ok())
                    .map(|BlockEntity(entry)| entry.clone()),
            );
            if let Some(raw) = raw {
                stored.block_entities.extend(raw.0.iter().cloned());
            }
        }
        Some(stored)
    }
}

impl SavedColumns<'_, '_> {
    pub(crate) fn take(&self, column: Entity) -> Option<StoredColumn> {
        let (column_sections, structures, record) = self.facts.get(column).ok()?;
        let mut stored = match self.saved_light_flag(column_sections) {
            Some(is_light_on) => {
                let mut stored = self.content.take(column)?;
                stored.is_light_on = is_light_on;
                stored
            }
            None => self.content.take_unlit(column)?,
        };
        stored.inhabited_time = record.map_or(0, |record| record.inhabited_time);
        stored.last_update = record.map_or(0, |record| record.last_update);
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
        Some(stored)
    }

    fn saved_light_flag(&self, column_sections: &ColumnSections) -> Option<bool> {
        column_sections.iter().try_fold(true, |on, lookup| {
            let SectionLookup::Loaded(section) = lookup else {
                return None;
            };
            match self.light.get(section) {
                Ok(&SavedLight::Kept { is_light_on }) => Some(on && is_light_on),
                Ok(SavedLight::Stale) | Err(_) => None,
            }
        })
    }
}

pub(crate) fn section_rows(column_sections: &ColumnSections) -> Option<Range<i32>> {
    let min_y = column_sections.min_section_y;
    let end = i32::try_from(column_sections.sections.len())
        .ok()?
        .checked_add(min_y)?;
    Some(min_y..end)
}
