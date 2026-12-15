use std::sync::Arc;

use crate::beta_caves::BetaCaveBlockIds;
use crate::generation_planner::{PlanCarving, PlanInputs};
use crate::modern_carvers::{CarverBiomeTable, ModernCarverBlockIds, whole_climate_space};
use crate::surface::{SurfaceIds, SurfaceStates};
use crate::terrain_plan_error::TerrainPlanError;
use crate::terrain_tables::{FillIds, PresetBiomeTables, TerrainTables, WorldIds};
use mcrs_minecraft_biome::biome_climate::BiomeClimate;
use mcrs_minecraft_biome::climate::ParameterPoint;
use mcrs_minecraft_biome::source::{BiomeSource, MultiNoiseBiomeSource};
use mcrs_minecraft_biome::zoom::obfuscate_seed;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_predicate::block_state::try_resolve_state;
use mcrs_minecraft_heightmap::HeightmapPredicates;
use mcrs_minecraft_registries::{Diagnostics, Registries};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_world_preset::chunk_generator::{ChunkGenerator, NoiseChunkGenerator};
use mcrs_minecraft_worldgen::beard::BeardifierPlacement;
use mcrs_minecraft_worldgen::router::{build_dimension_router, dimension_beardifier_placement};
use mcrs_minecraft_worldgen_carver::config::CarverConfig;
use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;
use mcrs_minecraft_worldgen_density_router::{
    CompileError, NoiseRouter, NoiseTerrain, RouterBuild,
};
use mcrs_minecraft_worldgen_feature::placer::WorldStates;
use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;
use mcrs_minecraft_worldgen_seed_map::{
    BiomeLookup, IndexInputs, StructureIndex, extent, origin_needs_spawn,
};
use mcrs_minecraft_worldgen_staging::RegionInputs;
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
use mcrs_minecraft_worldgen_surface::compile::MaterialProgram;
use mcrs_voxel::SectionPos;
use tracing::error;

pub struct TerrainInputs<'a> {
    pub tables: &'a TerrainTables,
    pub registries: &'a Registries,
    pub blocks: &'a Blocks,
    pub seed: u64,
    pub build: RouterBuild,
}

pub struct NoiseCarvers<'a> {
    pub generator: &'a NoiseChunkGenerator,
    table: Option<CarverBiomeTable>,
}

pub struct TerrainPlan {
    terrain: Arc<NoiseTerrain>,
    material: Arc<MaterialProgram>,
    blocks: Arc<BlockDefinitions>,
    biome_source: Arc<BiomeSource>,
    preset_tables: PresetBiomeTables,
    predicates: HeightmapPredicates,
    carvers: Option<Arc<CarverBiomeTable>>,
    surface_ids: SurfaceIds,
    fill_ids: FillIds,
}

#[derive(Clone)]
pub struct TerrainContext {
    pub terrain: Option<Arc<NoiseTerrain>>,
    pub material: Option<Arc<MaterialProgram>>,
    pub blocks: Arc<BlockDefinitions>,
    pub y_sections: Arc<[i32]>,
    pub biome: Option<Arc<BiomeSource>>,
    pub predicates: HeightmapPredicates,
    pub program: ColumnProgram,
}

#[derive(Clone)]
pub struct ColumnProgram {
    pub generator: ColumnGenerator,
    pub biomes: ColumnBiomes,
    pub carvers: Option<Arc<CarverBiomeTable>>,
}

#[derive(Clone)]
pub enum ColumnGenerator {
    Beta {
        ids: BetaCaveBlockIds,
    },
    Modern {
        surface: Option<(SurfaceIds, SurfaceStates)>,
        carver_blocks: ModernCarverBlockIds,
    },
}

impl TerrainPlan {
    pub fn carvers<'a>(
        tables: &TerrainTables,
        dimension: &ResourceLocationBuf,
        generator: &'a ChunkGenerator,
    ) -> Result<NoiseCarvers<'a>, TerrainPlanError> {
        let ChunkGenerator::Noise(generator) = generator else {
            return Err(TerrainPlanError::NoColumnGenerator);
        };
        Ok(NoiseCarvers {
            generator,
            table: carver_table(tables, dimension, &generator.biome_source)?,
        })
    }

    pub fn build(
        inputs: &TerrainInputs<'_>,
        dimension: &ResourceLocationBuf,
        carvers: NoiseCarvers<'_>,
        structures: Option<&DimensionStructureTables>,
    ) -> Result<Self, TerrainPlanError> {
        let NoiseCarvers { generator, table } = carvers;
        let noise_settings = inputs
            .registries
            .registry::<NoiseGeneratorSettings>()
            .ok_or(TerrainPlanError::NoNoiseSettingsRegistry)?;
        let (Some(settings), Some(settings_name)) = (
            noise_settings.get(generator.settings),
            noise_settings.name(generator.settings),
        ) else {
            return Err(TerrainPlanError::UnknownNoiseSettings {
                settings: generator.settings,
            });
        };
        if let Some(structures) = structures {
            refuse_misplaced_beardifier(
                inputs.registries,
                dimension,
                settings_name,
                settings,
                structures,
            )?;
        }
        let (terrain, material) = build_router(
            inputs.registries,
            settings,
            inputs.seed,
            inputs.build,
            &inputs.blocks.0,
        )
        .map_err(TerrainPlanError::RouterCompile)?;
        if let Some(structures) = structures {
            origin_needs_spawn(structures, &terrain.router).map_err(|error| {
                TerrainPlanError::OriginNeedsSpawn {
                    dimension: dimension.clone(),
                    set: error.set,
                }
            })?;
        }
        #[cfg(feature = "jit")]
        let terrain = {
            let mut terrain = terrain;
            let kernels = terrain.router.compile_jit();
            tracing::info!(%dimension, ?kernels, "compiled the density kernels");
            terrain
        };
        tracing::info!(%dimension, seed = inputs.seed, "compiled the dimension noise router");
        let tables = inputs.tables;
        let preset_tables = match &generator.biome_source {
            BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(_)) => {
                tables.preset_tables.as_ref().cloned()
            }
            _ => Ok(PresetBiomeTables::default()),
        };
        match (&tables.ids, preset_tables) {
            (Ok(WorldIds { surface, fill }), Ok(preset_tables)) => Ok(TerrainPlan {
                terrain: Arc::new(terrain),
                material: Arc::new(material),
                blocks: Arc::clone(&inputs.blocks.0),
                biome_source: Arc::new(generator.biome_source.clone()),
                preset_tables,
                predicates: tables.predicates.clone(),
                carvers: table.map(Arc::new),
                surface_ids: *surface,
                fill_ids: fill.clone(),
            }),
            (ids, presets) => Err(TerrainPlanError::MissingNames(missing_names(
                ids.as_ref().err(),
                presets.err(),
            ))),
        }
    }

    #[must_use]
    pub fn router(&self) -> &NoiseRouter {
        &self.terrain.router
    }

    #[must_use]
    pub fn context(&self, min_y: i32, section_count: u32) -> TerrainContext {
        let blocks = &self.blocks;
        let biome = &self.biome_source;
        let multi_noise = match biome.as_ref() {
            BiomeSource::MultiNoise(multi) => match self.preset_tables.table_of(multi) {
                Ok(table) => Some(table),
                Err(error) => {
                    error!(%error, "the multi-noise biome source has no climate table");
                    None
                }
            },
            _ => None,
        };
        let fill_ids = &self.fill_ids;
        let generator = match biome.as_ref() {
            BiomeSource::Beta { .. } => ColumnGenerator::Beta {
                ids: BetaCaveBlockIds::resolve(blocks),
            },
            _ => ColumnGenerator::Modern {
                surface: Some((self.surface_ids, SurfaceStates::new(blocks))),
                carver_blocks: ModernCarverBlockIds::resolve(
                    blocks,
                    (fill_ids.uncarvable.into_iter())
                        .flat_map(|tag| fill_ids.block_tags.members(tag)),
                ),
            },
        };
        let biomes = ColumnBiomes::new(Some(biome.as_ref()), multi_noise, Some(fill_ids.end))
            .unwrap_or_else(|error| {
                error!(%error, "a biome of the source does not fit the palette");
                ColumnBiomes::None
            });
        TerrainContext {
            terrain: Some(Arc::clone(&self.terrain)),
            material: Some(Arc::clone(&self.material)),
            blocks: Arc::clone(blocks),
            y_sections: dimension_y_sections(&self.terrain.router, min_y, section_count),
            biome: Some(Arc::clone(biome)),
            predicates: self.predicates.clone(),
            program: ColumnProgram {
                generator,
                biomes,
                carvers: self.carvers.clone(),
            },
        }
    }

    #[must_use]
    pub fn index_inputs(
        &self,
        ctx: &TerrainContext,
        tables: &DimensionStructureTables,
        world: &WorldStates,
        climate: &[BiomeClimate],
    ) -> IndexInputs {
        let router = &self.terrain.router;
        let multi_noise = match &ctx.program.biomes {
            ColumnBiomes::MultiNoise(table) => Some(table),
            _ => None,
        };
        let (accessor_min_y, accessor_height) = match ctx.y_sections.first() {
            Some(&first) => (
                first << SectionPos::BITS,
                (ctx.y_sections.len() as i32) << SectionPos::BITS,
            ),
            None => (router.noise.min_y, router.noise.height.get() as i32),
        };
        IndexInputs {
            tables: Arc::new(tables.clone()),
            seed: router.world_seed as i64,
            terrain: Arc::clone(&self.terrain),
            biomes: BiomeLookup::new(
                multi_noise,
                Some(self.biome_source.as_ref()),
                self.fill_ids.end,
            ),
            predicates: ctx.predicates.clone(),
            world: Arc::new(world.clone()),
            climate: Arc::from(climate),
            accessor_min_y,
            accessor_height,
        }
    }
}

impl TerrainContext {
    #[must_use]
    pub fn region_inputs(&self) -> Option<RegionInputs<'_>> {
        let router = &self.terrain.as_deref()?.router;
        Some(RegionInputs {
            blocks: &self.blocks,
            y_sections: &self.y_sections,
            predicates: &self.predicates,
            height: self.height_context(),
            biomes: &self.program.biomes,
            router,
            zoom_seed: obfuscate_seed(router.world_seed as i64),
        })
    }

    pub fn height_context(&self) -> HeightContext {
        if let Some(terrain) = self.terrain.as_deref() {
            extent(&terrain.router)
        } else {
            let min_y = self
                .y_sections
                .first()
                .map_or(0, |&bottom| bottom << SectionPos::BITS);
            HeightContext {
                min_y,
                depth: (self.y_sections.len() as i32) << SectionPos::BITS,
                sea_level: min_y,
            }
        }
    }

    #[must_use]
    pub fn plan_inputs<'a>(&'a self, index: Option<&'a StructureIndex>) -> Option<PlanInputs<'a>> {
        let router = &self.terrain.as_deref()?.router;
        let carving = match (&self.program.generator, self.program.carvers.as_deref()) {
            (ColumnGenerator::Modern { .. }, Some(table)) => PlanCarving::Regions(table),
            (ColumnGenerator::Beta { .. }, Some(table)) => PlanCarving::Windows(table),
            _ => PlanCarving::None,
        };
        Some(PlanInputs {
            router,
            world_seed: router.world_seed as i64,
            height: extent(router),
            carving,
            structures: index,
        })
    }
}

pub fn dimension_y_sections(router: &NoiseRouter, min_y: i32, section_count: u32) -> Arc<[i32]> {
    let config_bottom = min_y >> SectionPos::BITS;
    let noise_bottom = router.noise.min_y >> SectionPos::BITS;
    let bottom = config_bottom.min(noise_bottom);
    let top = (config_bottom + section_count as i32)
        .max(noise_bottom + (router.noise.height.get() as i32 >> SectionPos::BITS));
    (bottom..top).collect()
}

fn missing_names(ids: Option<&Diagnostics>, presets: Option<&Diagnostics>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    for missing in [ids, presets].into_iter().flatten() {
        diagnostics.extend(missing.iter().cloned());
    }
    diagnostics
}

fn carver_table(
    tables: &TerrainTables,
    dimension: &ResourceLocationBuf,
    source: &BiomeSource,
) -> Result<Option<CarverBiomeTable>, TerrainPlanError> {
    let Some(carvers) = tables.carvers.as_ref() else {
        return Ok(None);
    };
    let carvers_of = |biome: usize| carvers.get(biome).cloned().unwrap_or_default();
    if let Some(table) = CarverBiomeTable::beta(source, |biome| carvers_of(biome.index())) {
        tracing::info!(%dimension, "resolved the Beta carver table");
        return Ok(Some(table));
    }
    let table = match source {
        BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(list)) => {
            let climate = tables
                .preset_tables
                .as_ref()
                .ok()
                .and_then(|presets| presets.get(*list));
            climate.map(|climate| {
                CarverBiomeTable::from_climate(climate.climate(), |biome| {
                    carvers_of(usize::from(biome))
                })
            })
        }
        BiomeSource::MultiNoise(MultiNoiseBiomeSource::Biomes(entries)) => {
            Some(CarverBiomeTable::from_entries(
                entries
                    .iter()
                    .map(|entry| (ParameterPoint::from(&entry.parameters), entry.biome))
                    .collect(),
                |biome| carvers_of(biome.index()),
            )?)
        }
        BiomeSource::Fixed { biome } => Some(CarverBiomeTable::from_entries(
            vec![(whole_climate_space(), *biome)],
            |biome| carvers_of(biome.index()),
        )?),
        _ => return Ok(None),
    };
    if let Some(table) = table {
        if table.runs(|carver| matches!(carver, CarverConfig::BetaCave)) {
            return Err(TerrainPlanError::BetaCaveOutsideBetaSource {
                dimension: dimension.clone(),
            });
        }
        tracing::info!(%dimension, entries = table.entry_count(), "resolved the carver table");
        Ok(Some(table))
    } else {
        tracing::info!(%dimension, "no carver table for this biome source");
        Ok(None)
    }
}

pub fn build_router(
    registries: &Registries,
    settings: &NoiseGeneratorSettings,
    seed: u64,
    build: RouterBuild,
    blocks: &BlockDefinitions,
) -> Result<(NoiseTerrain, MaterialProgram), CompileError> {
    let block = |state: &_| try_resolve_state(blocks, state).map(|state| state.number().into());
    build_dimension_router(registries, settings, seed, build, &block)
}

pub fn refuse_misplaced_beardifier(
    registries: &Registries,
    dimension: &ResourceLocationBuf,
    settings_name: &ResourceLocationBuf,
    settings: &NoiseGeneratorSettings,
    tables: &DimensionStructureTables,
) -> Result<(), TerrainPlanError> {
    if tables.live.is_empty() {
        return Ok(());
    }
    match (
        dimension_beardifier_placement(registries, settings),
        tables.adapted().next(),
    ) {
        (BeardifierPlacement::RootAddend, _) | (BeardifierPlacement::Absent, None) => Ok(()),
        (BeardifierPlacement::Misplaced, _) => Err(TerrainPlanError::BeardifierMisplaced {
            dimension: dimension.clone(),
            settings: settings_name.clone(),
        }),
        (BeardifierPlacement::Absent, Some(structure)) => {
            Err(TerrainPlanError::BeardifierMissing {
                dimension: dimension.clone(),
                settings: settings_name.clone(),
                structure: structure.id.clone(),
            })
        }
    }
}
