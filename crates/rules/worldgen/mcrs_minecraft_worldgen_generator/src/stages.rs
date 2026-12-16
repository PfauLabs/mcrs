use crate::feature_program::{FeatureProgram, biome_climates};
use crate::features::{FeatureTables, possible_biomes};
use crate::generator::decoration_seed;
use crate::plan_error::PlanError;
use crate::resolver::world_states;
use crate::structure_place::{column_clip, place_structures};
use crate::structures::live_sets;
use crate::world_tables::{MissingTable, WorldTables, WorldTablesError};
use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_registries::{IdSet, Namer, Registries, Tags};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_worldgen_feature::{
    compile::build_feature_steps,
    placer::{
        ColumnDecoration, DeniedAccesses, FeatureBuffers, SurviveRules, WorldStates, decorate,
    },
    proto::FeatureStepList,
};
use mcrs_minecraft_worldgen_seed_map::StructureIndex;
use mcrs_minecraft_worldgen_staging::ColumnRegion;
use mcrs_minecraft_worldgen_structure::{frozen::DimensionStructureTables, piece::Start};
use mcrs_minecraft_worldgen_terrain::{
    TerrainContext, TerrainInputs, TerrainPlan, TerrainPlanError,
};
use mcrs_voxel::{BlockPos, ColumnPos};
use std::{ops::Range, sync::Arc};
use tracing::error;

#[derive(Clone)]
pub struct DimensionWorldgen {
    pub terrain: TerrainContext,
    pub structures: Arc<StructureIndex>,
    pub decoration: FeatureDecoration,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DimensionWorldgenError {
    #[error(transparent)]
    Terrain(#[from] TerrainPlanError),
    #[error(transparent)]
    Features(#[from] PlanError),
}

impl DimensionWorldgen {
    pub fn build(
        inputs: &TerrainInputs<'_>,
        tables: &WorldTables,
        dimension: &ResourceLocationBuf,
        generator: &ChunkGenerator,
        min_y: i32,
        section_count: u32,
    ) -> Result<Self, DimensionWorldgenError> {
        let carvers = TerrainPlan::carvers(inputs.tables, dimension, generator)?;
        let decoration = FeatureDecoration::plan(
            tables,
            inputs.registries,
            inputs.blocks,
            inputs.seed,
            dimension,
            &carvers.generator.biome_source,
        )?;
        let climate = biome_climates(&tables.features.climate, inputs.registries)
            .map_err(PlanError::FeatureProgram)?;
        let terrain = TerrainPlan::build(inputs, dimension, carvers, &decoration.structures)?
            .context(min_y, section_count);
        let structures = StructureIndex::new(
            Arc::clone(&decoration.structures),
            Arc::clone(&terrain.terrain),
            terrain.program.biomes.clone(),
            terrain.predicates.clone(),
            Arc::clone(&decoration.features.world),
            climate,
            &terrain.y_sections,
        )
        .map_err(|error| TerrainPlanError::OriginNeedsSpawn {
            dimension: dimension.clone(),
            set: error.set,
        })?;
        Ok(DimensionWorldgen {
            terrain,
            structures: Arc::new(structures),
            decoration,
        })
    }
}

#[derive(Clone)]
pub struct FeaturePlan {
    pub program: Arc<FeatureProgram>,
    pub world: Arc<WorldStates>,
}

impl FeaturePlan {
    fn build(
        tables: &WorldTables,
        registries: &Registries,
        blocks: &Blocks,
        seed: u64,
        dimension: &ResourceLocationBuf,
        biome_order: Vec<ResourceLocationBuf>,
        structures: &DimensionStructureTables,
    ) -> Result<Self, PlanError> {
        let sources = &tables.features;
        let world = world_states(&blocks.0, registries).map_err(PlanError::FeatureProgram)?;
        let biome_files = registries.registry::<BiomeFile>();
        let steps = biome_order
            .iter()
            .map(|id| {
                biome_files
                    .and_then(|biomes| biomes.get(biomes.by_name(id)?))
                    .map(|biome| {
                        decoration_steps(&biome.features, registries, &sources.placed_tags)
                    })
                    .ok_or_else(|| PlanError::UnloadedBiome(id.clone()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let entries: Vec<&[FeatureStepList]> = steps.iter().map(Vec::as_slice).collect();
        let built =
            build_feature_steps(&entries, &sources.loaded).map_err(PlanError::FeatureSteps)?;
        tracing::info!(
            %dimension,
            steps = built.steps.len(),
            features = built.steps.iter().map(Vec::len).sum::<usize>(),
            "resolved the feature steps"
        );
        let program = FeatureProgram::build(
            &FeatureTables {
                features: built,
                biome_order,
                climate: sources.climate.clone(),
            },
            &sources.loaded,
            &blocks.0,
            registries,
            seed as i64,
            Some(&structures.frozen),
            &world,
        )
        .map_err(PlanError::FeatureProgram)?;
        Ok(FeaturePlan {
            program: Arc::new(program),
            world: Arc::new(world),
        })
    }
}

#[derive(Clone)]
pub struct FeatureDecoration {
    pub features: FeaturePlan,
    pub structures: Arc<DimensionStructureTables>,
    pub seed: u64,
}

impl FeatureDecoration {
    fn plan(
        tables: &WorldTables,
        registries: &Registries,
        blocks: &Blocks,
        seed: u64,
        dimension: &ResourceLocationBuf,
        source: &BiomeSource,
    ) -> Result<Self, PlanError> {
        let biome_order = possible_biomes(source, registries, &tables.parameter_lists)
            .ok_or(PlanError::UnknownBiomeSource)?;
        let structures = structure_tables(tables, registries, dimension, &biome_order)?;
        let features = FeaturePlan::build(
            tables,
            registries,
            blocks,
            seed,
            dimension,
            biome_order,
            &structures,
        )?;
        Ok(FeatureDecoration {
            features,
            structures,
            seed,
        })
    }

    #[must_use]
    pub fn rung_count(&self) -> usize {
        self.features.program.rung_count()
    }

    #[must_use]
    pub fn structure_steps(&self, rung: usize) -> Option<Range<usize>> {
        let steps = self.features.program.rung_steps(rung)?;
        self.structures.places_in(&steps).then_some(steps)
    }

    #[must_use]
    pub fn world_states(&self) -> &WorldStates {
        &self.features.world
    }

    #[must_use]
    pub fn survive_rules(&self) -> &SurviveRules {
        self.features.program.survive_rules()
    }

    pub fn run(
        &self,
        region: &mut ColumnRegion<'_>,
        rung: usize,
        starts: &[(ColumnPos, Start)],
        buffers: &mut FeatureBuffers,
    ) {
        let FeaturePlan { program, world, .. } = &self.features;
        let col = region.center();
        let Some(steps) = program.rung_steps(rung) else {
            return;
        };

        let FeatureBuffers {
            placer,
            nested,
            ore,
            tree,
            slots,
            present,
        } = buffers;
        slots.clear();
        for snapshot in region.snapshots() {
            for section in snapshot.sections.iter().flatten() {
                section.1.for_each_distinct(|biome| {
                    if let Some(slot) = program.slot_of(biome)
                        && !slots.contains(&slot)
                    {
                        slots.push(slot);
                    }
                });
            }
        }
        program.present(slots, present);
        let starts = if self.structures.places_in(&steps) {
            starts
        } else {
            &[]
        };
        if starts.is_empty()
            && present
                .iter()
                .skip(steps.start)
                .take(steps.len())
                .all(FixedBitSet::is_clear)
        {
            return;
        }

        let origin = BlockPos::new(col.x * 16, region.inputs().height.min_y, col.z * 16);
        let clip = column_clip(col, region.inputs().y_sections);
        let mut column = ColumnDecoration {
            volume: &mut *region,
            states: world,
            origin,
            clip,
            seed: decoration_seed(self.seed as i64, origin.x, origin.z),
        };
        let mut run = program.run(nested, ore, tree);
        for step in steps {
            let mut denied = DeniedAccesses::default();
            if let Err(error) = place_structures(
                &self.structures.frozen,
                program,
                &mut run,
                &mut column,
                &mut denied,
                starts,
                step,
            ) {
                error!(%error, column = ?col, step, "the structures of this step stop placing");
            }
            report_structures(&denied, col, step);
            decorate(
                program.rows(present, step..step + 1),
                |feature| &feature.nested.placement,
                |biome, step, index| program.carries(biome, step, index),
                &mut column,
                placer,
                |(step, index), feature, site, at| match &feature.nested.generator {
                    Some(generator) => {
                        let carries = |biome: u8| program.carries(biome, step, index);
                        generator.place(&mut run, site, at, &carries)
                    }
                    None => false,
                },
                |(step, _), feature, first| {
                    error!(
                        column = ?col, step, feature = %feature.name, at = %first,
                        "a placed feature wrote outside its placement area; those writes are dropped"
                    );
                },
            );
        }
        region.spawn_entities(run.spawns);
    }
}

fn report_structures(denied: &DeniedAccesses, column: ColumnPos, step: usize) {
    let Some(first) = denied.first() else {
        return;
    };
    error!(
        ?column, step, at = %first,
        "the structures of this step wrote outside the region they may access; those writes are dropped"
    );
}

fn structure_tables(
    tables: &WorldTables,
    registries: &Registries,
    dimension: &ResourceLocationBuf,
    biome_order: &[ResourceLocationBuf],
) -> Result<Arc<DimensionStructureTables>, PlanError> {
    let frozen = &tables.structures;
    let biomes = registries
        .registry::<BiomeFile>()
        .ok_or(WorldTablesError::Missing(MissingTable::Structures))?;
    let mut mask = FixedBitSet::with_capacity(biomes.len());
    for name in biome_order {
        if let Some(id) = biomes.by_name(name) {
            mask.insert(id.index());
        }
    }
    let live = live_sets(frozen, &mask).map_err(PlanError::StructureSets)?;
    tracing::info!(
        %dimension,
        live_sets = live.len(),
        candidates = live.iter().map(|(_, structures)| structures.len()).sum::<usize>(),
        "resolved the structure sets"
    );
    Ok(Arc::new(DimensionStructureTables {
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
