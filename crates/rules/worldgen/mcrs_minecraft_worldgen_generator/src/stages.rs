use crate::feature_program::{FeatureProgram, biome_climates};
use crate::features::{FeatureTables, possible_biomes};
use crate::generator::{RunScratch, decoration_seed};
use crate::plan_error::PlanError;
use crate::resolver::world_states;
use crate::structure_place::{column_clip, place_structures};
use crate::structures::live_sets;
use crate::world_tables::{FeatureSources, MissingTable, WorldTables, WorldgenInputs};
use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::{biome_climate::BiomeClimate, source::BiomeSource};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_registries::{IdSet, Namer, Registries, Tags};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::{
    compile::build_feature_steps,
    placer::{DeniedAccesses, PlacerBuffers, WorldStates, decorate},
    proto::FeatureStepList,
    template::Template,
};
use mcrs_minecraft_worldgen_staging::{ColumnRegion, Decoration};
use mcrs_minecraft_worldgen_structure::{frozen::DimensionStructureTables, piece::Start};
use mcrs_voxel::{BlockPos, ColumnPos};
use std::{collections::BTreeMap, ops::Range, sync::Arc};
use tracing::{error, warn};

#[derive(Default)]
pub struct DecorationScratch {
    pub(crate) placer: PlacerBuffers,
    pub(crate) pool: RunScratch,
}

#[derive(Clone)]
pub struct FeaturePlan {
    pub program: Arc<FeatureProgram>,
    pub world: Arc<WorldStates>,
    pub climate: Arc<[BiomeClimate]>,
}

#[derive(Clone)]
pub struct FeatureDecoration {
    pub features: Option<FeaturePlan>,
    pub structures: Option<Arc<DimensionStructureTables>>,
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
        let biome_order = possible_biomes(source, registries, &tables.parameter_lists)
            .ok_or(PlanError::UnknownBiomeSource)?;
        let structures = structure_tables(&inputs, dimension, &biome_order)?;
        let features = if let Some(sources) = &tables.features {
            let world = world_states(&blocks.0, registries).map_err(PlanError::FeatureProgram)?;
            let program = feature_program(
                &inputs,
                sources,
                dimension,
                biome_order,
                structures.as_deref(),
                &world,
            )?;
            let climate =
                biome_climates(&sources.climate, registries).map_err(PlanError::FeatureProgram)?;
            Some(FeaturePlan {
                program: Arc::new(program),
                world: Arc::new(world),
                climate,
            })
        } else {
            warn!(%dimension, "no feature program for this dimension; it will place no features");
            None
        };
        Ok(FeatureDecoration {
            features,
            structures,
            seed,
        })
    }

    fn rung_count(&self) -> usize {
        self.features
            .as_ref()
            .map_or(0, |features| features.program.rung_count())
    }

    fn structure_steps(&self, rung: usize) -> Option<Range<usize>> {
        let steps = self.features.as_ref()?.program.rung_steps(rung)?;
        self.structures
            .as_deref()?
            .places_in(&steps)
            .then_some(steps)
    }

    fn structure_tables(&self) -> Option<&DimensionStructureTables> {
        self.structures.as_deref()
    }

    fn world_states(&self) -> Option<&WorldStates> {
        self.features.as_ref().map(|features| &*features.world)
    }

    fn climate(&self) -> Option<&[BiomeClimate]> {
        self.features.as_ref().map(|features| &*features.climate)
    }

    fn would_survive(
        &self,
        state: VoxelId,
        at: BlockPos,
        get: impl FnMut(BlockPos) -> VoxelId,
    ) -> bool {
        match &self.features {
            Some(features) => features
                .program
                .would_survive(&features.world, state, at, get),
            None => true,
        }
    }

    fn run(
        &self,
        region: &mut ColumnRegion<'_, Self>,
        rung: usize,
        starts: &[(ColumnPos, Start)],
        decoration: &mut DecorationScratch,
    ) {
        let Some(FeaturePlan { program, world, .. }) = &self.features else {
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
        let seed = decoration_seed(self.seed as i64, origin.x, origin.z);
        let clip = column_clip(col, &region.inputs().y_sections);
        let DecorationScratch { placer, pool } = decoration;
        let mut run = program.run(std::mem::take(pool));
        for step in steps {
            let mut denied = DeniedAccesses::default();
            if let Some(tables) = &self.structures
                && let Err(error) = place_structures(
                    &tables.frozen,
                    program,
                    &mut run,
                    region,
                    world,
                    &mut denied,
                    starts,
                    step,
                    clip,
                    seed,
                )
            {
                error!(%error, column = ?col, step, "the structures of this step stop placing");
            }
            report_structures(&denied, col, step);
            decorate(
                program.rows(&present, step..step + 1),
                |feature| &feature.nested.placement,
                |biome, step, index| program.carries(biome, step, index),
                region,
                world,
                placer,
                origin,
                seed,
                |(step, index), feature, site, at| match &feature.nested.generator {
                    Some(generator) => {
                        let carries = |biome: u16| program.carries(biome, step, index);
                        generator.place(&mut run, site, at, &carries)
                    }
                    None => false,
                },
                |(step, _), feature, first, count| {
                    error!(
                        column = ?col, step, feature = %feature.name, count, at = %first.at,
                        kind = ?first.kind, why = %first.why,
                        "a placed feature reached outside its placement area; \
                         those reads give the far value and those writes are dropped"
                    );
                },
            );
        }
        region.spawn_entities(run.spawns);
        *pool = run.scratch;
    }
}

fn report_structures(denied: &DeniedAccesses, column: ColumnPos, step: usize) {
    let Some(first) = denied.first() else {
        return;
    };
    error!(
        ?column, step, count = denied.count(), at = %first.at, kind = ?first.kind, why = %first.why,
        "the structures of this step reached outside the region they may access; those reads give the far value and those writes are dropped"
    );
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

pub(crate) struct PlanInputs<'a> {
    pub(crate) tables: &'a WorldTables,
    pub(crate) registries: &'a Registries,
    pub(crate) blocks: &'a Blocks,
    pub(crate) seed: u64,
}

pub(crate) fn structure_tables(
    inputs: &PlanInputs<'_>,
    dimension: &ResourceLocationBuf,
    biome_order: &[ResourceLocationBuf],
) -> Result<Option<Arc<DimensionStructureTables>>, PlanError> {
    let Some(frozen) = inputs.tables.structures.as_ref() else {
        return Ok(None);
    };
    let Some(biomes) = inputs.registries.registry::<BiomeFile>() else {
        return Ok(None);
    };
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
    Ok(Some(Arc::new(DimensionStructureTables {
        frozen: Arc::clone(frozen),
        live,
    })))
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
    biome_order: Vec<ResourceLocationBuf>,
    structures: Option<&DimensionStructureTables>,
    world: &WorldStates,
) -> Result<FeatureProgram, PlanError> {
    let registries = inputs.registries;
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
