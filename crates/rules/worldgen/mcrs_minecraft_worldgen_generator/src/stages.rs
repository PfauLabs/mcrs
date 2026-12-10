use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::biome_climate::BiomeClimate;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::placer::{PlacerScratch, WorldStates, decorate};
use mcrs_minecraft_worldgen_feature::template::Template;
use mcrs_minecraft_worldgen_staging::{ColumnRegion, Decoration};
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
use mcrs_minecraft_worldgen_structure::piece::Start;
use mcrs_voxel::{BlockPos, ColumnPos};
use tracing::{error, warn};

use crate::dimension_plan::{PlanInputs, feature_program, structure_tables};
use crate::feature_program::FeatureProgram;
use crate::generator::{RunScratch, decoration_seed};
use crate::plan_error::PlanError;
use crate::resolver::world_states;
use crate::structures::place::{column_clip, place_structures};
use crate::world_tables::{MissingTable, WorldTables, WorldgenInputs};

#[derive(Default)]
pub struct DecorationScratch {
    pub(crate) placer: PlacerScratch,
    pub(crate) pool: RunScratch,
}

#[derive(Clone)]
pub struct FeatureDecoration {
    pub features: Option<Arc<FeatureProgram>>,
    pub structures: Option<Arc<DimensionStructureTables>>,
    pub world: Option<Arc<WorldStates>>,
    pub seed: u64,
}

impl Decoration for FeatureDecoration {
    type Tables = WorldTables;
    type Scratch = DecorationScratch;
    type Error = PlanError;

    fn tables(
        registries: &Registries,
        blocks: &Blocks,
        templates: BTreeMap<ResourceLocationBuf, Template>,
    ) -> Result<WorldTables, PlanError> {
        let tables = WorldTables::build(WorldgenInputs {
            registries,
            blocks,
            templates,
        })?;
        for missing in tables.missing() {
            log_missing(missing);
        }
        Ok(tables)
    }

    fn plan(
        tables: &WorldTables,
        registries: &Registries,
        blocks: &Blocks,
        seed: u64,
        dimension: &ResourceLocationBuf,
        source: &BiomeSource,
    ) -> Result<Self, PlanError> {
        let inputs = PlanInputs {
            tables,
            registries,
            blocks,
            seed,
        };
        let structures = structure_tables(&inputs, dimension, source);
        let (features, world) = match &tables.features {
            Some(sources) => {
                let world =
                    world_states(&blocks.0, registries).map_err(PlanError::FeatureProgram)?;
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
            None => {
                warn!(%dimension, "no feature program for this dimension; it will place no features");
                (None, None)
            }
        };
        Ok(FeatureDecoration {
            features,
            structures,
            world,
            seed,
        })
    }

    fn rung_count(&self) -> usize {
        self.features
            .as_deref()
            .map_or(0, FeatureProgram::rung_count)
    }

    fn structure_steps(&self, rung: usize) -> Option<Range<usize>> {
        let steps = self.features.as_deref()?.rung_steps(rung)?;
        self.structures
            .as_deref()?
            .places_in(&steps)
            .then_some(steps)
    }

    fn structure_tables(&self) -> Option<&DimensionStructureTables> {
        self.structures.as_deref()
    }

    fn world_states(&self) -> Option<&WorldStates> {
        self.world.as_deref()
    }

    fn climate(&self) -> Option<&[BiomeClimate]> {
        self.features.as_deref().map(FeatureProgram::climate)
    }

    fn would_survive(
        &self,
        state: VoxelId,
        at: BlockPos,
        get: impl Fn(BlockPos) -> VoxelId,
    ) -> bool {
        match (self.features.as_deref(), self.world.as_deref()) {
            (Some(program), Some(world)) => program.would_survive(world, state, at, get),
            _ => true,
        }
    }

    fn run(
        &self,
        region: &mut ColumnRegion<'_, Self>,
        rung: usize,
        starts: &[(ColumnPos, Start)],
        decoration: &mut DecorationScratch,
    ) {
        let Some(program) = self.features.as_deref() else {
            return;
        };
        let col = region.center();
        let Some(steps) = program.rung_steps(rung) else {
            return;
        };

        let mut slots: Vec<usize> = Vec::new();
        for snapshot in region.snapshots() {
            for section in snapshot.sections.iter().flatten() {
                section.1.for_each_distinct(|biome| {
                    if let Some(slot) = program.slot_of(u16::from(biome))
                        && !slots.contains(&slot)
                    {
                        slots.push(slot);
                    }
                });
            }
        }
        let present = program.present(&slots);
        let starts = match &self.structures {
            Some(tables) if tables.places_in(&steps) => starts,
            _ => &[],
        };
        if starts.is_empty() && present[steps.clone()].iter().all(FixedBitSet::is_clear) {
            return;
        }

        let origin = BlockPos::new(col.x * 16, region.inputs().height.min_y, col.z * 16);
        let seed = decoration_seed(self.seed as i64, origin.x, origin.z);
        let clip = column_clip(col, &region.inputs().y_sections);
        let DecorationScratch { placer, pool } = decoration;
        let mut run = program.run(std::mem::take(pool));
        for step in steps {
            if let Some(tables) = &self.structures {
                place_structures(
                    &tables.frozen,
                    program,
                    &mut run,
                    region,
                    starts,
                    step,
                    clip,
                    seed,
                );
            }
            decorate(
                &present,
                step..step + 1,
                |step, index| program.chain(step, index),
                |biome, step, index| program.carries(biome, step, index),
                region,
                placer,
                origin,
                seed,
                |(step, index), region, rng, at| match program.generator_at(step, index) {
                    Some(generator) => {
                        let carries = |biome: u16| program.carries(biome, step, index);
                        generator.place(&mut run, region, rng, at, &carries)
                    }
                    None => false,
                },
            );
        }
        region.spawn_entities(run.spawns);
        *pool = run.scratch;
    }
}

fn log_missing(missing: &MissingTable) {
    match missing {
        MissingTable::Structures => error!(
            "the registries declare no structure set, structure, template pool or biome registry; no dimension gets structures"
        ),
        MissingTable::Features => error!(
            "the registries declare no feature, placed feature, processor list, block state provider or biome registry; no dimension gets a feature program"
        ),
    }
}
