use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_registries::{IdSet, Namer, Registries, Tags};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_feature::compile::build_feature_steps;
use mcrs_minecraft_worldgen_feature::placer::WorldStates;
use mcrs_minecraft_worldgen_feature::proto::FeatureStepList;
use mcrs_minecraft_worldgen_seed_map::StructureIndex;
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
use mcrs_minecraft_worldgen_terrain::{TerrainInputs, TerrainPlan};

use crate::feature_program::FeatureProgram;
use crate::features::{FeatureTables, possible_biomes};
use crate::plan_error::PlanError;
use crate::resolver::world_states;
use crate::stages::FillContext;
use crate::structures::live_sets;
use crate::world_tables::{FeatureSources, WorldTables};

pub struct DimensionPlan {
    terrain: TerrainPlan,
    features: Option<Arc<FeatureProgram>>,
    structures: Option<Arc<DimensionStructureTables>>,
    world: Option<Arc<WorldStates>>,
}

struct PlanInputs<'a> {
    tables: &'a WorldTables,
    registries: &'a Registries,
    blocks: &'a Blocks,
    seed: u64,
}

impl DimensionPlan {
    pub fn build(
        terrain: &TerrainInputs<'_>,
        tables: &WorldTables,
        dimension: &ResourceLocationBuf,
        generator: &ChunkGenerator,
    ) -> Result<Self, PlanError> {
        let inputs = PlanInputs {
            tables,
            registries: terrain.registries,
            blocks: terrain.blocks,
            seed: terrain.seed,
        };
        let carvers = TerrainPlan::carvers(terrain.tables, dimension, generator)?;
        let source = &carvers.generator.biome_source;
        let structures = structure_tables(&inputs, dimension, source);
        let (features, world) = match &tables.features {
            Some(sources) => {
                let world = world_states(&inputs.blocks.0, inputs.registries)
                    .map_err(PlanError::FeatureProgram)?;
                let program = feature_program(
                    &inputs,
                    sources,
                    dimension,
                    source,
                    structures.as_deref(),
                    &world,
                )?;
                (Some(Arc::new(program)), Some(Arc::new(world)))
            }
            None => (None, None),
        };
        let terrain = TerrainPlan::build(terrain, dimension, carvers, structures.as_deref())?;
        Ok(DimensionPlan {
            terrain,
            features,
            structures,
            world,
        })
    }

    #[must_use]
    pub fn router(&self) -> Option<&NoiseRouter> {
        Some(self.terrain.router())
    }

    #[must_use]
    pub fn fill_context(&self, min_y: i32, section_count: u32) -> FillContext {
        let terrain = self.terrain.context(min_y, section_count);
        let structures = self.structures.as_ref().and_then(|tables| {
            let inputs = self.terrain.index_inputs(
                &terrain,
                Arc::clone(tables),
                self.world.clone().unwrap_or_default(),
                self.features
                    .as_ref()
                    .map_or_else(|| Arc::from([]), |program| program.climate()),
            );
            match StructureIndex::new(inputs) {
                Ok(index) => Some(Arc::new(index)),
                Err(error) => {
                    tracing::error!(%error, "the dimension has no structure index");
                    None
                }
            }
        });
        FillContext {
            terrain,
            structures,
            world: self.world.clone(),
            features: self.features.clone(),
        }
    }
}

fn structure_tables(
    inputs: &PlanInputs<'_>,
    dimension: &ResourceLocationBuf,
    source: &BiomeSource,
) -> Option<Arc<DimensionStructureTables>> {
    let frozen = inputs.tables.structures.as_ref()?;
    let biomes = inputs.registries.registry::<BiomeFile>()?;
    let mut mask = FixedBitSet::with_capacity(biomes.len());
    for name in possible_biomes(source, inputs.registries, &inputs.tables.parameter_lists) {
        if let Some(id) = biomes.by_name(&name) {
            mask.insert(id.index());
        }
    }
    let live = live_sets(frozen, &mask);
    tracing::info!(
        %dimension,
        live_sets = live.len(),
        candidates = live.iter().map(|(_, structures)| structures.len()).sum::<usize>(),
        "resolved the structure sets"
    );
    Some(Arc::new(DimensionStructureTables {
        frozen: Arc::clone(frozen),
        live,
    }))
}

fn decoration_steps(
    steps: &[IdSet<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>],
    registries: &Registries,
    tags: &Tags<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>,
) -> Vec<FeatureStepList> {
    steps
        .iter()
        .map(|step| {
            step.ids(tags)
                .filter_map(|id| Some(Holder::Reference(Namer::name(registries, id)?.clone())))
                .collect()
        })
        .collect()
}

fn feature_program(
    inputs: &PlanInputs<'_>,
    sources: &FeatureSources,
    dimension: &ResourceLocationBuf,
    source: &BiomeSource,
    structures: Option<&DimensionStructureTables>,
    world: &WorldStates,
) -> Result<FeatureProgram, PlanError> {
    let registries = inputs.registries;
    let biome_order = possible_biomes(source, registries, &inputs.tables.parameter_lists);
    let biome_files = registries.registry::<BiomeFile>();
    let steps = biome_order
        .iter()
        .map(|id| {
            biome_files
                .and_then(|biomes| biomes.get(biomes.by_name(id)?))
                .map(|biome| decoration_steps(&biome.features, registries, &sources.placed_tags))
                .ok_or_else(|| PlanError::UnloadedBiome(id.clone()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let entries: Vec<&[FeatureStepList]> = steps.iter().map(Vec::as_slice).collect();
    let built = build_feature_steps(&entries, &sources.loaded).map_err(PlanError::FeatureSteps)?;
    tracing::info!(
        %dimension,
        steps = built.steps.len(),
        features = built.steps.iter().map(Vec::len).sum::<usize>(),
        "resolved the feature steps"
    );
    FeatureProgram::build(
        &FeatureTables {
            features: built,
            biome_order,
            climate: sources.climate.clone(),
        },
        &sources.loaded,
        &inputs.blocks.0,
        registries,
        inputs.seed as i64,
        structures.map(|structure_tables| &*structure_tables.frozen),
        world,
    )
    .map_err(PlanError::FeatureProgram)
}
