use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_registries::{IdSet, Namer, Registries, Tags};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::compile::build_feature_steps;
use mcrs_minecraft_worldgen_feature::placer::WorldStates;
use mcrs_minecraft_worldgen_feature::proto::FeatureStepList;
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;

use crate::feature_program::FeatureProgram;
use crate::features::{FeatureTables, possible_biomes};
use crate::plan_error::PlanError;
use crate::structures::live_sets;
use crate::world_tables::{FeatureSources, WorldTables};

pub(crate) struct PlanInputs<'a> {
    pub(crate) tables: &'a WorldTables,
    pub(crate) registries: &'a Registries,
    pub(crate) blocks: &'a Blocks,
    pub(crate) seed: u64,
}

pub(crate) fn structure_tables(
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

pub(crate) fn feature_program(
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
