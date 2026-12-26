use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::{Query, Res, Single, SystemParam};
use glam::DVec3;
use mcrs_minecraft_biome::biome_climate::{BiomeClimate, RAIN_TEMPERATURE, temperature};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimension::{HasSkyLight, HasWeather, SeaLevel};
use mcrs_minecraft_engine_section::{DimensionView, WorldView};
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_heightmap::HeightmapKinds;
use mcrs_minecraft_light_engine::block_light::{BlockLightRegistry, block_light_registry};
use mcrs_minecraft_light_engine::sky_column::is_under_open_sky;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_volume::Volume;
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

use crate::block_hurts::BakeError;

pub(crate) struct RainTables {
    climates: Box<[BiomeClimate]>,
    lights: BlockLightRegistry,
}

impl RainTables {
    pub(crate) fn bake(blocks: &Blocks, registries: &CurrentRegistries) -> Result<Self, BakeError> {
        let biomes = registries
            .registry::<BiomeFile>()
            .ok_or(BakeError::Missing("the biome registry"))?;
        Ok(Self {
            climates: biomes
                .iter()
                .map(|(_, _, biome)| BiomeClimate::from(biome))
                .collect(),
            lights: BlockLightRegistry(block_light_registry(blocks)),
        })
    }
}

type RainyDimension = (With<HasWeather>, With<HasSkyLight>);

#[derive(SystemParam)]
pub(crate) struct Rain<'w, 's> {
    weather: Option<Res<'w, Weather>>,
    tables: Res<'w, Baked<RainTables>>,
    motion: Option<Res<'w, BlockHeightmapPredicates>>,
    dimension: Option<Single<'w, 's, (Entity, &'static SeaLevel), RainyDimension>>,
    world: WorldView<'w, 's>,
    biomes: Query<'w, 's, &'static BiomePalette>,
}

impl Rain<'_, '_> {
    pub(crate) fn wets(&self, position: DVec3, height: f32) -> bool {
        if !self
            .weather
            .as_ref()
            .is_some_and(|weather| weather.level.rains())
        {
            return false;
        }
        let Some((dimension, sea_level)) = self.dimension.as_deref() else {
            return false;
        };
        let Some(view) = self.world.get(*dimension) else {
            return false;
        };
        let feet = BlockPos::from(position);
        let top = BlockPos::from(position + DVec3::Y * f64::from(height));
        self.falls_at(&view, **sea_level, feet)
            || (top != feet && self.falls_at(&view, **sea_level, top))
    }

    fn falls_at(&self, view: &DimensionView, SeaLevel(sea_level): SeaLevel, at: BlockPos) -> bool {
        let Some(motion) = &self.motion else {
            return false;
        };
        self.climate(view, at).is_some_and(|climate| {
            climate.has_precipitation && temperature(climate, at, sea_level) >= RAIN_TEMPERATURE
        }) && is_under_open_sky(view, &self.tables.lights.0, at, |state| {
            motion.0.get(state.into()).contains(HeightmapKinds::MOTION)
        })
    }

    fn climate(&self, view: &DimensionView, at: BlockPos) -> Option<&BiomeClimate> {
        let bounds = view.bounds();
        let stored = BlockPos::new(at.x, at.y.clamp(bounds.min.y, bounds.max.y), at.z);
        let section = view.section_entity(SectionPos::from(stored))?;
        let biome = self.biomes.get(section).ok()?.get(LocalPos::from(stored));
        self.tables.climates.get(usize::from(biome))
    }
}
