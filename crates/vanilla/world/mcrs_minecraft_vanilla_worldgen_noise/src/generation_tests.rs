use crate::NoiseWorldgenPlugin;
use crate::generation_input::GenerationInput;
use crate::generation_stage::{GenerationStage, InFlightStage, fill_group_span, top_of_ladder};
use crate::plan_dimensions::{NoisePlan, plan};
use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::AssetPlugin;
use bevy_math::IVec3;
use bevy_tasks::{TaskPool, TaskPoolBuilder, block_on};
use mcrs_engine_link::{InlineEnd, Link, Placement, Stage as _};
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_assets::packs::{PackLayering, PackRoots, register_pack_sources};
use mcrs_minecraft_biome::source::MultiNoiseBiomeSource;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::TypedBlockEntity;
use mcrs_minecraft_chunk::{ChunkBlocks, VoxelId};
use mcrs_minecraft_client_jar::installed_vanilla;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_column_lifecycle::ColumnCoverage;
use mcrs_minecraft_engine_columns::HeightmapPredicatesPlugin;
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome, GenerationPin};
use mcrs_minecraft_engine_dimension::DimensionTypeConfig;
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_random::QuartPos;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_registry_fixtures::{blocks, test_registries};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, StructureGeneration, bake};
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use mcrs_minecraft_worldgen_generator::generate_area;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;
use mcrs_minecraft_worldgen_generator::world_tables::WorldStructures;
use mcrs_minecraft_worldgen_generator_fixtures::column_plans::{plan_alone, starts_alone};
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::column_biomes;
use mcrs_minecraft_worldgen_generator_fixtures::ladder::{
    Column, Consumer, Dimension, Region, decode, fill_context, region_columns,
};
use mcrs_minecraft_worldgen_generator_fixtures::structures::{
    parse_state, resolve, template_files,
};
use mcrs_minecraft_worldgen_generator_fixtures::surface::{
    fill_context as surface_fill_context, overworld_biome_registry, overworld_material_router,
};
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;
use mcrs_minecraft_worldgen_staging::{ColumnBlocks, PlaceBuffers, run_region};
use mcrs_minecraft_worldgen_staging::{FilledSnapshot, RegionSnapshots, Stage, region_column};
use mcrs_minecraft_worldgen_terrain::{FillGroup, FillWorker, fill_pooled};
use mcrs_voxel::ColumnPos;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

fn stored(answer: GenerationAnswer) -> Option<StoredColumn> {
    match answer.outcome {
        GenerationOutcome::Generated(stored) => Some(*stored),
        GenerationOutcome::Abandoned | GenerationOutcome::Failed => None,
    }
}

fn generated_blocks(answer: GenerationAnswer) -> Option<BTreeMap<i32, ChunkBlocks>> {
    let stored = stored(answer)?;
    let rows = stored.min_section_y..;
    Some(
        rows.zip(stored.sections)
            .map(|(y, section)| (y, section.blocks))
            .collect(),
    )
}

#[derive(Clone, Copy, Debug)]
enum Order {
    Spiral,
    RowMajor,
    Shuffled(u64),
}

fn scramble(seed: u64, col: ColumnPos) -> u64 {
    let mut h = seed
        ^ u64::from(col.x as u32).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ u64::from(col.z as u32).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^ (h >> 33)
}

fn ordered(cols: &[ColumnPos], order: Order) -> Vec<ColumnPos> {
    let mut cols = cols.to_vec();
    match order {
        Order::Spiral => cols.sort_by_key(|c| (c.x * c.x + c.z * c.z, c.z, c.x)),
        Order::RowMajor => cols.sort_by_key(|c| (c.z, c.x)),
        Order::Shuffled(seed) => cols.sort_by_key(|c| scramble(seed, *c)),
    }
    cols
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Evict {
    Never,
    OnTicks,
    UnderARun,
}

#[derive(Clone, Copy, Debug)]
struct Drive {
    threads: usize,
    order: Order,
    evict: Evict,
}

fn machine_parallelism() -> usize {
    bevy_tasks::available_parallelism()
}

fn pool(threads: usize) -> &'static TaskPool {
    static POOLS: Mutex<BTreeMap<usize, &'static TaskPool>> = Mutex::new(BTreeMap::new());
    let mut pools = POOLS.lock().expect("no test panics while it builds a pool");
    pools.entry(threads).or_insert_with(|| {
        Box::leak(Box::new(
            TaskPoolBuilder::new()
                .thread_name("ChunkGen".to_string())
                .num_threads(threads)
                .build(),
        ))
    })
}

const EVICT_FIRINGS: usize = 6;

fn force_eviction(
    generation: &mut GenerationStage,
    wanted: &[ColumnPos],
    evict: Evict,
    after_a_merge: bool,
    rungs: usize,
) -> usize {
    let reach = 2 * rungs as i32;
    let halo: Vec<ColumnPos> = wanted
        .iter()
        .flat_map(|u| {
            (-reach..=reach).flat_map(move |dx| {
                (-reach..=reach).map(move |dz| ColumnPos::new(u.x + dx, u.z + dz))
            })
        })
        .collect();
    if after_a_merge
        && !wanted.iter().any(|col| {
            generation
                .store
                .stage(*col)
                .is_some_and(|at| at >= Stage::Merged(0))
        })
    {
        return 0;
    }
    let mut evicted = 0;
    for col in halo {
        if generation.is_in_flight(col) || generation.store.stage(col) != Some(Stage::Filled) {
            continue;
        }
        let under_a_run = (0..9).any(|slot| {
            generation
                .store
                .stage(region_column(col, slot))
                .is_some_and(|at| at >= Stage::Ran(0))
        });
        if evict == Evict::UnderARun && !under_a_run {
            continue;
        }
        generation.evict(col);
        evicted += 1;
    }
    evicted
}

fn run_parallel(dim: &Dimension, wanted: &[ColumnPos], drive: Drive) -> (Region, usize) {
    let layout = dim.ctx.terrain.layout;
    let mut stage = stage_covering_elsewhere(&dim.ctx, pool(drive.threads));
    let mut end = InlineEnd::new();

    let rungs = dim.ctx.decoration.rung_count();
    let requests = ordered(wanted, drive.order);
    let mut generated: BTreeMap<ColumnPos, BTreeMap<i32, ChunkBlocks>> = BTreeMap::new();
    let mut next = 0usize;
    let mut evicted = 0usize;
    let mut firings = 0usize;

    loop {
        if let Some(&col) = requests.get(next) {
            next += 1;
            stage.receive(view_want(col));
        }

        for answer in end.step(&mut stage) {
            let column = answer.column;
            let Some(rows) = generated_blocks(answer) else {
                panic!("{drive:?} dropped {column:?} with no view sent");
            };
            generated.entry(column).or_default().extend(rows);
        }
        assert!(
            stage.in_flight.len() <= 2 * drive.threads,
            "{drive:?}: {} tasks went to the pool, more than its threads and a look-ahead of one \
             task per thread",
            stage.in_flight.len()
        );

        let generation = &mut stage;
        match drive.evict {
            Evict::OnTicks if firings < EVICT_FIRINGS => {
                let n = force_eviction(generation, wanted, drive.evict, false, rungs);
                if n > 0 {
                    firings += 1;
                    evicted += n;
                }
            }
            Evict::UnderARun if firings < 2 => {
                let n = force_eviction(generation, wanted, drive.evict, firings == 1, rungs);
                if n > 0 {
                    firings += 1;
                    evicted += n;
                }
            }
            _ => {}
        }

        let all_requested = next == requests.len();
        if all_requested
            && requests.iter().all(|col| {
                generated
                    .get(col)
                    .is_some_and(|rows| layout.section_ys().all(|y| rows.contains_key(&y)))
            })
        {
            break;
        }
        if stage.has_work() {
            continue;
        }
        let ended = block_on(end.wait(&mut stage));
        assert!(
            ended || !all_requested,
            "{drive:?} stopped with nothing on the pool before it generated the region"
        );
    }

    let standing: Vec<(ColumnPos, Column)> = wanted
        .iter()
        .filter_map(|col| {
            let merged = stage.store.merged(*col)?;
            Some((*col, decode(&merged.sections)))
        })
        .collect();

    let region = region_of(layout, &requests, &generated);
    check_standing(drive, standing, &region);
    (region, evicted)
}

fn region_of(
    layout: ColumnLayout,
    requests: &[ColumnPos],
    generated: &BTreeMap<ColumnPos, BTreeMap<i32, ChunkBlocks>>,
) -> Region {
    requests
        .iter()
        .map(|&col| {
            let column = layout
                .section_ys()
                .map(|y| {
                    let blocks = generated
                        .get(&col)
                        .and_then(|rows| rows.get(&y))
                        .unwrap_or_else(|| panic!("{col:?} was generated without its blocks"));
                    (0..ColumnBlocks::SECTION_VOLUME)
                        .map(|index| {
                            blocks
                                .get(index & 15, index >> 8, (index >> 4) & 15)
                                .unwrap()
                                .into()
                        })
                        .collect()
                })
                .collect();
            (col, column)
        })
        .collect()
}

fn check_standing(drive: Drive, standing: Vec<(ColumnPos, Column)>, region: &Region) {
    for (col, merged) in standing {
        let landed = region.get(&col).expect("every wanted column was generated");
        assert_eq!(
            merged.len(),
            landed.len(),
            "{drive:?}: the merged {col:?} carries a different number of sections"
        );
        for (slot, (merged, landed)) in merged.iter().zip(landed.iter()).enumerate() {
            assert!(
                merged == landed,
                "{drive:?}: the merged {col:?} left section slot {slot} \
                 unlike the one it generated"
            );
        }
    }
}

fn run_oracle(dim: &Dimension, wanted: &[ColumnPos]) -> Region {
    let min = ColumnPos::new(
        wanted.iter().map(|c| c.x).min().unwrap(),
        wanted.iter().map(|c| c.z).min().unwrap(),
    );
    let max = ColumnPos::new(
        wanted.iter().map(|c| c.x).max().unwrap(),
        wanted.iter().map(|c| c.z).max().unwrap(),
    );
    generate_area(
        &dim.ctx.terrain,
        &dim.ctx.structures,
        &dim.ctx.decoration,
        min,
        max,
    )
    .expect("the area generates")
    .into_iter()
    .map(|(col, merged)| (col, decode(&merged.sections)))
    .collect()
}

#[derive(Default)]
struct Census {
    compared: usize,
    differ: BTreeMap<(u16, u16), usize>,
    first: Option<String>,
}

impl Census {
    fn total(&self) -> usize {
        self.differ.values().sum()
    }

    fn take(&mut self, want: &Region, got: &Region, label: &str) {
        for (col, want_column) in want {
            let got_column = got
                .get(col)
                .unwrap_or_else(|| panic!("{label}: {col:?} never arrived"));
            assert_eq!(
                want_column.len(),
                got_column.len(),
                "{label}: {col:?} carries a different number of sections"
            );
            for (slot, (want_cells, got_cells)) in
                want_column.iter().zip(got_column.iter()).enumerate()
            {
                for index in 0..want_cells.len() {
                    let (x, y, z) = (index & 15, index >> 8, (index >> 4) & 15);
                    self.compared += 1;
                    let (want, got) = (want_cells[index], got_cells[index]);
                    if want == got {
                        continue;
                    }
                    *self.differ.entry((want.0, got.0)).or_default() += 1;
                    self.first.get_or_insert_with(|| {
                        let (cx, cz) = (col.x, col.z);
                        format!(
                            "{label}: column ({cx}, {cz}) section slot {slot} at \
                             ({x}, {y}, {z}): want {want:?}, got {got:?}"
                        )
                    });
                }
            }
        }
    }
}

fn small_drives() -> Vec<Drive> {
    vec![
        Drive {
            threads: machine_parallelism(),
            order: Order::Spiral,
            evict: Evict::Never,
        },
        Drive {
            threads: machine_parallelism(),
            order: Order::RowMajor,
            evict: Evict::OnTicks,
        },
    ]
}

fn run_writes(dim: &Dimension, wanted: &[ColumnPos]) -> (usize, usize) {
    let ctx = &dim.ctx;
    let mut filled: BTreeMap<ColumnPos, Arc<FilledSnapshot>> = BTreeMap::new();
    let inputs = ctx.terrain.region_inputs();
    let mut place_buffers = PlaceBuffers::default();
    let mut fill_scratch = FillWorker::default();
    let mut column = ColumnBlocks::new(ctx.terrain.layout);
    let fill = |col: ColumnPos, column: &mut ColumnBlocks, scratch: &mut FillWorker| {
        Arc::new(
            fill_pooled(
                &ctx.terrain,
                &ctx.structures,
                col,
                plan_alone(ctx, col),
                &mut FillGroup::default(),
                column,
                scratch,
            )
            .expect("the dimension has a noise router"),
        )
    };
    let (mut carried, mut crossed) = (0usize, 0usize);
    for &col in wanted {
        let snapshots: RegionSnapshots = std::array::from_fn(|slot| {
            let at = region_column(col, slot);
            filled
                .entry(at)
                .or_insert_with(|| fill(at, &mut column, &mut fill_scratch))
                .clone()
        });
        for rung in 0..ctx.decoration.rung_count() {
            let starts = starts_alone(ctx, col, rung);
            for (target, delta) in run_region(
                &inputs,
                &ctx.decoration.support,
                &snapshots,
                &mut column,
                &mut place_buffers,
                |region, feature| ctx.decoration.run(region, rung, &starts, feature),
            ) {
                if delta.writes.is_empty() {
                    continue;
                }
                carried += 1;
                crossed += usize::from(target != col);
            }
        }
    }
    (carried, crossed)
}

const VILLAGE: Consumer = Consumer::Structure {
    id: "minecraft:village_plains",
    biome: "minecraft:plains",
};

const MONUMENT: Consumer = Consumer::Structure {
    id: "minecraft:monument",
    biome: "minecraft:deep_frozen_ocean",
};

const MINESHAFT: Consumer = Consumer::Structure {
    id: "minecraft:mineshaft",
    biome: "minecraft:plains",
};

fn assert_region_agrees(consumer: Consumer, radius: i32, drives: &[Drive]) {
    let dim = fill_context(consumer);
    let layout = dim.ctx.terrain.layout;
    let wanted: Vec<ColumnPos> = region_columns(radius)
        .into_iter()
        .map(|col| ColumnPos::new(col.x + dim.centre.x, col.z + dim.centre.z))
        .collect();
    let oracle = run_oracle(&dim, &wanted);
    assert_eq!(
        oracle.len(),
        wanted.len(),
        "the oracle skipped a column of the region"
    );

    let (carried, crossed) = run_writes(&dim, &wanted);
    assert!(
        carried > 0,
        "{consumer:?} wrote nothing anywhere: the comparison below would hold \
         between two pipelines that both do nothing"
    );
    if consumer != MONUMENT {
        assert!(
            crossed > 0,
            "{consumer:?} wrote only into the columns that ran: nothing reaches the \
             ring, so no ordering the drives vary is observable"
        );
    } else {
        assert_eq!(
            crossed, 0,
            "{consumer:?} wrote past the clip of the column that ran"
        );
    }

    let mut census = Census::default();
    for drive in drives {
        let (parallel, evicted) = run_parallel(&dim, &wanted, *drive);
        assert!(
            drive.evict == Evict::Never || evicted > 0,
            "{drive:?} asked for an eviction and never found a snapshot to evict"
        );
        census.take(&oracle, &parallel, &format!("{consumer:?} {drive:?}"));
    }

    let per_column = layout.sections().get() as usize * ColumnBlocks::SECTION_VOLUME;
    assert_eq!(
        census.compared,
        wanted.len() * per_column * drives.len(),
        "a run went uncompared"
    );
    assert!(
        census.differ.is_empty(),
        "{} of {} blocks differ: {:?}\nfirst {:?}",
        census.total(),
        census.compared,
        census.differ,
        census.first
    );
}

fn want(link: &mut Link<GenerationStage>, col: ColumnPos) {
    link.send(view_want(col));
}

fn view_want(column: ColumnPos) -> GenerationInput {
    GenerationInput::Want {
        column,
        pin: GenerationPin::View,
    }
}

const ELSEWHERE: ColumnPos = ColumnPos::new(100_000, 100_000);

fn covered(column: ColumnPos) -> GenerationInput {
    GenerationInput::Views {
        views: Vec::new(),
        coverage: vec![ColumnCoverage::Entered(column)],
    }
}

fn stage_covering_elsewhere(ctx: &DimensionWorldgen, pool: &'static TaskPool) -> GenerationStage {
    let mut stage = GenerationStage::new(pool, ctx.terrain.layout.section_ys());
    stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
    stage.receive(covered(ELSEWHERE));
    stage
}

fn generated_rows(link: &mut Link<GenerationStage>) -> BTreeMap<i32, ChunkBlocks> {
    block_on(link.answered());
    let mut rows = BTreeMap::new();
    for answer in link.outputs() {
        let Some(blocks) = generated_blocks(answer) else {
            panic!("the stage dropped a column with no view sent");
        };
        rows.extend(blocks);
    }
    rows
}

#[test]
fn the_ladder_generates_the_column_the_fill_produced() {
    for placement in [Placement::Inline, Placement::Thread] {
        the_ladder_generates_the_filled_column(placement);
    }
}

fn the_ladder_generates_the_filled_column(placement: Placement) {
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;
    use mcrs_minecraft_worldgen_terrain::fill_pooled;

    let col = ColumnPos::new(1, -2);
    let ctx = bare_fill_context(Arc::new(build_beta_router().unwrap()));
    let layout = ctx.terrain.layout;
    let rows = layout.section_ys();
    let mut link = Link::new(GenerationStage::new(pool(2), rows.clone()), placement);
    link.send(GenerationInput::Context(Box::new(ctx.clone())));

    want(&mut link, col);
    let generated = generated_rows(&mut link);
    assert_eq!(
        generated.keys().copied().collect::<Vec<i32>>(),
        rows.collect::<Vec<i32>>(),
        "{placement:?}: the ladder never generated the column"
    );

    let mut scratch = FillWorker::default();
    let mut group = FillGroup::default();
    let mut column = ColumnBlocks::new(ctx.terrain.layout);
    let alone = fill_pooled(
        &ctx.terrain,
        &ctx.structures,
        col,
        plan_alone(&ctx, col),
        &mut group,
        &mut column,
        &mut scratch,
    )
    .expect("the dimension has a noise router");
    let bottom = layout.min_section_y();
    for (y, got) in &generated {
        let want = alone.sections[(y - bottom) as usize]
            .as_ref()
            .expect("the fill produced this section");
        for cell in 0..ColumnBlocks::SECTION_VOLUME {
            let local = mcrs_voxel::LocalPos::from_index(cell);
            let (x, ly, z) = (local.x() as usize, local.y() as usize, local.z() as usize);
            assert_eq!(
                got.get(x, ly, z).map(VoxelId::from),
                want.0.get(x, ly, z),
                "{placement:?}: section {y} diverged at ({x}, {ly}, {z})"
            );
        }
    }
}

#[test]
fn a_fill_task_takes_the_owed_columns_of_its_group_on_any_pool() {
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;

    let ctx = bare_fill_context(Arc::new(build_beta_router().unwrap()));
    let square: BTreeSet<ColumnPos> = (4..8)
        .flat_map(|x| (-8..-4).map(move |z| ColumnPos::new(x, z)))
        .collect();
    let apart = ColumnPos::new(8, -8);
    for num_threads in [1, 64] {
        let mut stage = GenerationStage::new(pool(num_threads), ctx.terrain.layout.section_ys());
        let mut end = InlineEnd::new();
        stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
        for &col in &square {
            stage.receive(view_want(col));
        }
        stage.receive(view_want(apart));
        assert_eq!(
            end.step(&mut stage).count(),
            0,
            "no column is generated yet"
        );

        let fills: Vec<BTreeSet<ColumnPos>> = stage
            .in_flight
            .iter()
            .filter_map(|stage| match stage {
                InFlightStage::Fill(group) => Some(group.columns().collect()),
                _ => None,
            })
            .collect();
        assert_eq!(
            fills,
            [square.clone(), BTreeSet::from([apart])],
            "{num_threads} threads: one task fills each group, with every owed column of it"
        );
    }
}

#[test]
fn a_column_that_left_every_view_is_abandoned() {
    let mut link = Link::new(
        GenerationStage::new(pool(machine_parallelism()), 0..1),
        Placement::Inline,
    );
    let stale = ColumnPos::new(100, 100);
    want(&mut link, stale);
    link.send(GenerationInput::Views {
        views: vec![ChunkTrackingView {
            center: ColumnPos::new(0, 0),
            distance: 2,
            section_rows: 1,
        }],
        coverage: Vec::new(),
    });
    block_on(link.answered());
    let abandoned: Vec<ColumnPos> = link
        .outputs()
        .filter(|answer| matches!(answer.outcome, GenerationOutcome::Abandoned))
        .map(|answer| answer.column)
        .collect();
    assert_eq!(abandoned, [stale], "a stale column is dropped");
}

#[test]
fn a_column_wanted_outside_every_view_after_the_views_arrived_is_generated() {
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;

    let ctx = bare_fill_context(Arc::new(build_beta_router().unwrap()));
    let mut stage = GenerationStage::new(pool(2), ctx.terrain.layout.section_ys());
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
    stage.receive(GenerationInput::Views {
        views: vec![ChunkTrackingView {
            center: ColumnPos::new(100, 100),
            distance: 2,
            section_rows: 1,
        }],
        coverage: Vec::new(),
    });
    let col = ColumnPos::new(0, 0);
    stage.receive(view_want(col));
    let mut answered = false;
    for _ in 0..10_000 {
        answered |= end.step(&mut stage).any(|answer| {
            answer.column == col && matches!(answer.outcome, GenerationOutcome::Generated(_))
        });
        if answered || !block_on(end.wait(&mut stage)) {
            break;
        }
    }
    assert!(answered, "a wanted column is generated outside every view");
}

#[test]
fn a_fill_that_finishes_outside_every_view_stays_staged_only_within_the_bound_of_a_covered_stage() {
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;

    let ctx = bare_fill_context(Arc::new(build_beta_router().unwrap()));
    let elsewhere = vec![ColumnCoverage::Entered(ELSEWHERE)];
    for (case, coverage, bound, kept) in [
        ("nothing is covered", Vec::new(), None, None),
        ("over the bound", elsewhere.clone(), Some(0), None),
        ("within the bound", elsewhere, None, Some(Stage::Delivered)),
    ] {
        let mut stage = GenerationStage::new(pool(1), ctx.terrain.layout.section_ys());
        if let Some(bound) = bound {
            stage.bound_releasable(bound);
        }
        let mut end = InlineEnd::new();
        stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
        let col = ColumnPos::new(0, 0);
        stage.receive(view_want(col));
        assert_eq!(
            end.step(&mut stage).count(),
            0,
            "{case}: no column is generated yet"
        );
        assert!(
            stage.is_in_flight(col),
            "{case}: the fill of the column started"
        );

        stage.receive(GenerationInput::Views {
            views: vec![ChunkTrackingView {
                center: ColumnPos::new(100, 100),
                distance: 2,
                section_rows: 1,
            }],
            coverage,
        });
        while !stage.in_flight.is_empty() {
            block_on(end.wait(&mut stage));
            let _ = end.step(&mut stage).count();
        }
        assert_eq!(stage.store.stage(col), kept, "{case}");
    }
}

#[test]
fn a_column_pinned_by_a_ticket_is_generated_while_a_view_crosses_the_abandon_line() {
    let ctx = fill_context(Consumer::ModernOre).ctx;
    assert!(
        ctx.decoration.rung_count() > 0,
        "the neighbours of the column feed it"
    );
    for centers in [[0, 1_000], [1_000, 2_000]] {
        let mut stage = GenerationStage::new(pool(1), ctx.terrain.layout.section_ys());
        let mut end = InlineEnd::new();
        stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
        let col = ColumnPos::new(0, 0);
        let view = |center: i32| ChunkTrackingView {
            center: ColumnPos::new(center, center),
            distance: 2,
            section_rows: 1,
        };
        stage.receive(view_want(col));
        stage.receive(GenerationInput::Want {
            column: col,
            pin: GenerationPin::Ticket,
        });
        let reach = stage.fill_reach();
        let mut staged: BTreeMap<ColumnPos, Stage> = BTreeMap::new();
        let mut generated = false;
        for step in 0..2_000 {
            let center = centers[step % 2];
            stage.receive(GenerationInput::Views {
                views: vec![view(center)],
                coverage: Vec::new(),
            });
            for answer in end.step(&mut stage) {
                assert_eq!(
                    answer.column, col,
                    "{centers:?}: only the pinned column is wanted"
                );
                match answer.outcome {
                    GenerationOutcome::Generated(_) => generated = true,
                    GenerationOutcome::Abandoned | GenerationOutcome::Failed => {
                        panic!("{centers:?}, step {step}: the pinned column was given up")
                    }
                }
            }
            if generated {
                break;
            }
            for neighbour in col.square(reach) {
                let now = stage.store.stage(neighbour);
                if let Some(&before) = staged.get(&neighbour) {
                    assert!(
                        now.is_some_and(|now| now >= before),
                        "{centers:?}, step {step}: {neighbour:?} fell from {before:?} to {now:?}"
                    );
                }
                if let Some(now) = now.filter(|&now| now >= Stage::Filled) {
                    staged.insert(neighbour, now);
                }
            }
            block_on(end.wait(&mut stage));
        }
        assert!(
            generated,
            "{centers:?}: the pinned column is generated in bounded steps"
        );
    }
}

#[test]
fn a_column_whose_generation_keeps_failing_is_answered_and_asked_again() {
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;

    let alone = bare_fill_context(Arc::new(build_beta_router().unwrap()));
    let laddered = fill_context(Consumer::ModernOre).ctx;
    assert!(
        laddered.decoration.rung_count() > 0,
        "the neighbours of the column feed it"
    );
    let (registry, ids) = overworld_biome_registry();
    let (terrain, material) = overworld_material_router(2, &ids);
    let overworld = surface_fill_context(
        terrain,
        material,
        registry,
        mcrs_minecraft_biome::source::BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_list_id(
                "minecraft:overworld",
            ),
        )),
    );
    for mut ctx in [alone, laddered] {
        let rungs = ctx.decoration.rung_count();
        let rows = ctx.terrain.layout.section_ys();
        ctx.terrain.program.biomes = overworld.terrain.program.biomes.clone();
        let mut stage = GenerationStage::new(pool(1), rows);
        let mut end = InlineEnd::new();
        stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
        let col = ColumnPos::new(i32::MAX / 16, 0);
        stage.receive(GenerationInput::Views {
            views: vec![ChunkTrackingView {
                center: ColumnPos::new(col.x + 1, col.z - 3),
                distance: 8,
                section_rows: 1,
            }],
            coverage: Vec::new(),
        });
        stage.receive(GenerationInput::Centres(vec![ColumnPos::new(col.x + 8, 0)]));
        for ask in 0..2 {
            stage.receive(view_want(col));
            let mut answers = Vec::new();
            for _ in 0..1_000 {
                answers.extend(
                    end.step(&mut stage)
                        .filter_map(|answer| match answer.outcome {
                            GenerationOutcome::Failed => Some(answer.column),
                            _ => None,
                        }),
                );
                assert!(
                    rungs == 0 || !stage.is_in_flight(col),
                    "a neighbour fails before the column itself fills"
                );
                if !block_on(end.wait(&mut stage)) && !stage.has_work() {
                    break;
                }
            }
            assert_eq!(answers, [col], "{rungs} rungs, ask {ask}");
            assert!(
                stage.priority_index.is_empty(),
                "{rungs} rungs, ask {ask}: the column is no longer wanted"
            );
            assert!(stage.is_idle(), "{rungs} rungs, ask {ask}");
            assert!(stage.attempts.is_empty(), "{rungs} rungs, ask {ask}");
        }
    }
}

#[test]
fn a_column_that_fails_after_a_neighbour_merged_is_generated_after_its_retry() {
    let ctx = fill_context(Consumer::ModernOre).ctx;
    assert!(
        ctx.decoration.rung_count() > 0,
        "the neighbours of the column feed it"
    );
    let mut stage = GenerationStage::new(pool(1), ctx.terrain.layout.section_ys());
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
    let wanted = [ColumnPos::new(0, 0), ColumnPos::new(1, 0)];
    for col in wanted {
        stage.receive(view_want(col));
    }
    let beside_a_merged_neighbour = |stage: &GenerationStage, col: ColumnPos| {
        !stage.is_in_flight(col)
            && stage
                .store
                .stage(col)
                .is_some_and(|at| at >= Stage::Filled && at < Stage::Delivered)
            && col.square(1).any(|neighbour| {
                stage
                    .store
                    .stage(neighbour)
                    .is_some_and(|at| at >= Stage::Merging(0))
            })
    };
    let mut failed = None;
    let mut answered = Vec::new();
    for step in 0..2_000 {
        answered.extend(end.step(&mut stage).map(|answer| match answer.outcome {
            GenerationOutcome::Generated(_) => Ok(answer.column),
            GenerationOutcome::Abandoned | GenerationOutcome::Failed => Err(answer.column),
        }));
        if failed.is_none()
            && let Some(col) = wanted
                .into_iter()
                .find(|&col| beside_a_merged_neighbour(&stage, col))
        {
            stage.fail(col);
            failed = Some(col);
        }
        if failed.is_some_and(|col| {
            answered
                .iter()
                .any(|answer| answer.as_ref().ok() == Some(&col))
        }) {
            break;
        }
        assert!(
            block_on(end.wait(&mut stage)) || stage.has_work(),
            "step {step}: the stage went idle with {failed:?} unanswered"
        );
    }
    let Some(failed) = failed else {
        panic!("no wanted column waited while a neighbour merged");
    };
    assert!(
        answered.contains(&Ok(failed)),
        "{failed:?} was not generated after its retry: {answered:?}"
    );
}

#[test]
fn a_stage_that_covers_nothing_is_empty_after_the_answer_of_a_column_whose_view_jumped_away() {
    let dim = fill_context(Consumer::ModernOre);
    let ctx = &dim.ctx;
    assert!(
        ctx.decoration.rung_count() > 0,
        "the neighbours of the column feed it"
    );
    let done = top_of_ladder(ctx.decoration.rung_count());
    let mut stage = GenerationStage::new(pool(1), ctx.terrain.layout.section_ys());
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
    let view = |x: i32| {
        vec![ChunkTrackingView {
            center: ColumnPos::new(x, dim.centre.z),
            distance: 2,
            section_rows: 1,
        }]
    };
    let col = dim.centre;
    stage.receive(GenerationInput::Views {
        views: view(col.x),
        coverage: Vec::new(),
    });
    stage.receive(view_want(col));
    let mut jumped = false;
    let mut generated = false;
    for _ in 0..10_000 {
        generated |= end.step(&mut stage).any(|answer| {
            answer.column == col && matches!(answer.outcome, GenerationOutcome::Generated(_))
        });
        let waited = block_on(end.wait(&mut stage));
        if !jumped
            && stage
                .store
                .stage(col)
                .is_some_and(|at| at >= done && at != Stage::Delivered)
        {
            stage.receive(GenerationInput::Views {
                views: view(col.x + 1_000),
                coverage: Vec::new(),
            });
            jumped = true;
        }
        if !waited && !stage.has_work() {
            break;
        }
    }
    assert!(jumped, "the column never owed its answer");
    assert!(
        generated,
        "the column that owed its answer was not answered"
    );
    let _ = end.step(&mut stage).count();
    let staged: Vec<(ColumnPos, Stage)> = stage.store.stages().collect();
    assert!(
        staged.is_empty(),
        "staging holds columns that no view and no want reach: {staged:?}"
    );
}

fn generate_one(stage: &mut GenerationStage, end: &mut InlineEnd<GenerationStage>, col: ColumnPos) {
    stage.receive(view_want(col));
    for _ in 0..10_000 {
        if end.step(stage).any(|answer| {
            answer.column == col && matches!(answer.outcome, GenerationOutcome::Generated(_))
        }) {
            return;
        }
        block_on(end.wait(stage));
    }
    panic!("{col:?} was not generated");
}

#[test]
fn a_want_beside_an_answered_column_climbs_from_its_staged_neighbours() {
    let dim = fill_context(Consumer::ModernOre);
    let mut stage = stage_covering_elsewhere(&dim.ctx, pool(1));
    let mut end = InlineEnd::new();
    let first = dim.centre;
    let beside = ColumnPos::new(first.x + 1, first.z);
    generate_one(&mut stage, &mut end, first);
    let reach = stage.fill_reach();
    let held: Vec<(ColumnPos, Option<Stage>)> = first
        .square(reach)
        .map(|col| (col, stage.store.stage(col)))
        .collect();
    assert!(
        held.iter().all(|(_, at)| at.is_some()),
        "the neighbours of an answered column were released: {held:?}"
    );
    generate_one(&mut stage, &mut end, beside);
    for (col, before) in held {
        let now = stage.store.stage(col);
        assert!(
            now >= before,
            "{col:?} fell from {before:?} to {now:?} and was filled again"
        );
    }
}

#[test]
fn a_bound_on_releasable_columns_evicts_the_oldest_first() {
    let dim = fill_context(Consumer::ModernOre);
    let mut stage = stage_covering_elsewhere(&dim.ctx, pool(1));
    let mut end = InlineEnd::new();
    let older = dim.centre;
    let newer = ColumnPos::new(older.x + 1_000, older.z);
    generate_one(&mut stage, &mut end, older);
    let staged_older = stage.store.columns_held();
    generate_one(&mut stage, &mut end, newer);
    let staged_newer = stage.store.columns_held() - staged_older;
    stage.bound_releasable(staged_newer);
    let _ = end.step(&mut stage).count();
    let reach = stage.fill_reach();
    let kept: Vec<ColumnPos> = older
        .square(reach)
        .filter(|&col| stage.store.stage(col).is_some())
        .collect();
    assert!(
        kept.is_empty(),
        "the older columns outlived the newer: {kept:?}"
    );
    assert_eq!(
        stage.store.columns_held(),
        staged_newer,
        "the newer columns were evicted"
    );
}

#[test]
fn the_staged_columns_near_a_view_outlive_the_bound_until_the_view_leaves() {
    let dim = fill_context(Consumer::ModernOre);
    let mut stage = stage_covering_elsewhere(&dim.ctx, pool(1));
    let mut end = InlineEnd::new();
    let near = dim.centre;
    let far = ColumnPos::new(near.x + 1_000, near.z);
    let view = ChunkTrackingView::new(near, 1, 1);
    let see = |views| GenerationInput::Views {
        views,
        coverage: Vec::new(),
    };
    stage.bound_releasable(0);
    stage.receive(see(vec![view]));
    generate_one(&mut stage, &mut end, near);
    settle(&mut stage, &mut end);
    let staged = stage.store.columns_held();
    assert!(staged > 0, "a step of the player reads the staged columns");

    stage.want(far, GenerationPin::Ticket);
    settle(&mut stage, &mut end);
    assert_eq!(
        stage.store.columns_held(),
        staged,
        "only the far columns go"
    );

    stage.receive(see(Vec::new()));
    settle(&mut stage, &mut end);
    assert_eq!(stage.store.columns_held(), 0);
}

#[test]
fn a_covered_column_that_is_delivered_holds_no_staged_columns_without_a_view() {
    let dim = fill_context(Consumer::ModernOre);
    let mut stage = GenerationStage::new(pool(1), dim.ctx.terrain.layout.section_ys());
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(dim.ctx.clone())));
    stage.receive(covered(dim.centre));
    generate_one(&mut stage, &mut end, dim.centre);
    settle(&mut stage, &mut end);
    assert_eq!(stage.store.columns_held(), 0);
}

#[test]
fn the_staged_columns_go_when_the_last_covered_column_leaves() {
    let dim = fill_context(Consumer::ModernOre);
    let mut stage = GenerationStage::new(pool(1), dim.ctx.terrain.layout.section_ys());
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(dim.ctx.clone())));
    let col = dim.centre;
    let last = ColumnPos::new(col.x + 1, col.z);
    stage.receive(covered(col));
    stage.receive(covered(last));
    generate_one(&mut stage, &mut end, col);
    settle(&mut stage, &mut end);
    let staged = stage.store.columns_held();
    assert!(staged > 0, "the neighbours of a covered column stay staged");

    for (left, kept) in [(col, staged), (last, 0)] {
        stage.receive(GenerationInput::Views {
            views: Vec::new(),
            coverage: vec![ColumnCoverage::Left(left)],
        });
        settle(&mut stage, &mut end);
        assert_eq!(stage.store.columns_held(), kept, "after {left:?} left");
    }
}

#[test]
fn a_filled_column_lays_its_bedrock_floor() {
    use mcrs_minecraft_biome::source::BiomeSource;

    use mcrs_minecraft_worldgen_terrain::fill_pooled;

    let (registry, ids) = overworld_biome_registry();
    let (terrain, material) = overworld_material_router(2, &ids);
    let ctx = surface_fill_context(
        terrain,
        material,
        registry,
        BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_list_id(
                "minecraft:overworld",
            ),
        )),
    );

    let col = ColumnPos::new(3, -7);

    let mut scratch = FillWorker::default();
    let mut group = FillGroup::default();
    let mut column = ColumnBlocks::new(ctx.terrain.layout);
    let snapshot = fill_pooled(
        &ctx.terrain,
        &ctx.structures,
        col,
        plan_alone(&ctx, col),
        &mut group,
        &mut column,
        &mut scratch,
    )
    .expect("the dimension has a noise router");

    let bedrock = VoxelId::from(
        corpus()
            .default_state("minecraft:bedrock")
            .unwrap()
            .number(),
    );
    let (palette, _) = snapshot.sections[0]
        .as_ref()
        .expect("the bottom section carries blocks");
    let mut states = Vec::with_capacity(ColumnBlocks::SECTION_VOLUME);
    palette.for_each(|state| states.push(state));
    assert!(
        states[..256].iter().all(|state| *state == bedrock),
        "the bottom of the world is open: the material rules never ran over this dispatch"
    );
}

#[test]
fn a_fixed_source_stores_the_ids_the_loader_numbered_its_biomes_with() {
    use mcrs_minecraft_biome::source::BiomeSource;
    use mcrs_minecraft_registries::Named;
    use mcrs_minecraft_resource_id::{Resolve, Resolver};

    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_worldgen_terrain::fill_pooled;

    let registries = test_registries().clone();
    let biomes = registries
        .entries::<mcrs_minecraft_worldgen_key::registry_keys::Biome>()
        .expect("the loader parses the biomes");
    let ids: std::collections::HashMap<String, u16> = biomes
        .names()
        .iter()
        .zip(0..)
        .map(|(name, id)| (name.to_string(), id))
        .collect();
    let (terrain, material) = overworld_material_router(2, &ids);
    let source = BiomeSource::resolve(
        serde_json::from_str::<BiomeSource<Named>>(
            r#"{"type":"minecraft:fixed","biome":"minecraft:desert"}"#,
        )
        .expect("a fixed biome source parses"),
        &registries,
    )
    .expect("the loader holds desert");
    let desert = Resolver::id::<Biome>(&registries, &"minecraft:desert".parse().unwrap())
        .expect("the loader holds desert")
        .narrow()
        .expect("a biome id the palette can store");
    let ctx = surface_fill_context(terrain, material, registries.clone(), source);

    let mut scratch = FillWorker::default();
    let mut group = FillGroup::default();
    let mut column = ColumnBlocks::new(ctx.terrain.layout);
    let snapshot = fill_pooled(
        &ctx.terrain,
        &ctx.structures,
        ColumnPos::new(3, -7),
        plan_alone(&ctx, ColumnPos::new(3, -7)),
        &mut group,
        &mut column,
        &mut scratch,
    )
    .expect("the dimension has a noise router");

    let mut cells = 0;
    for (_, biomes) in snapshot.sections.iter().flatten() {
        for (x, y, z) in
            (0..16).flat_map(|x| (0..16).flat_map(move |y| (0..16).map(move |z| (x, y, z))))
        {
            assert_eq!(biomes.get(x, y, z), Some(desert));
            cells += 1;
        }
    }
    assert!(cells > 0, "the column stored no biome cell");
}

#[test]
fn the_parallel_ladder_generates_ores_that_write_across_columns() {
    let drive = Drive {
        threads: 2,
        order: Order::Shuffled(0xD317A),
        evict: Evict::UnderARun,
    };
    assert_region_agrees(Consumer::ModernOre, 1, &[drive]);
}

mod exhaustive {
    use super::*;

    #[test]
    fn the_parallel_ladder_generates_the_oracle_region() {
        for consumer in [Consumer::BetaOre, Consumer::Corpus, VILLAGE, MONUMENT] {
            assert_region_agrees(consumer, 1, &small_drives());
        }
    }

    #[test]
    fn each_want_is_answered_over_many_random_histories() {
        assert_random_wants_are_answered(6..44, 80);
    }
}

#[test]
fn a_generated_monument_keeps_its_start_and_references_on_disk_and_when_asked_again() {
    let dim = fill_context(MONUMENT);
    let mut stage = stage_covering_elsewhere(&dim.ctx, pool(machine_parallelism()));
    let mut end = InlineEnd::new();
    let column = dim.centre;
    let mut structures = Vec::new();
    for _ in 0..2 {
        stage.receive(view_want(column));
        let mut answered = None;
        for _ in 0..10_000 {
            answered = end.step(&mut stage).find(|answer| answer.column == column);
            if answered.is_some() || !block_on(end.wait(&mut stage)) {
                break;
            }
        }
        let answer = answered.expect("the column was answered");
        structures.push(stored(answer).expect("the column was stored").structures);
        let ctx = stage.ctx.clone().expect("the context arrived");
        let inputs = ctx.terrain.plan_inputs(&ctx.structures);
        stage.planner.retain(&inputs, [], 0);
    }
    let id = ResourceLocationBuf::minecraft("monument").unwrap();
    assert_eq!(
        structures[0].starts.get(&id).map(|start| start.references),
        Some(0)
    );
    assert_eq!(
        structures[0].references.get(&id),
        Some(&BTreeSet::from([column])),
        "the first delivery carries the monument references"
    );
    assert_eq!(
        structures[1].references, structures[0].references,
        "the second delivery lost the structure references"
    );

    let neighbour = ColumnPos::new(column.x + 1, column.z);
    let mut link = Link::new(
        GenerationStage::new(
            pool(machine_parallelism()),
            dim.ctx.terrain.layout.section_ys(),
        ),
        Placement::Inline,
    );
    link.send(GenerationInput::Context(Box::new(dim.ctx.clone())));
    want(&mut link, neighbour);
    block_on(link.answered());
    let touched = link
        .outputs()
        .find(|answer| answer.column == neighbour)
        .and_then(stored)
        .expect("the neighbour was stored")
        .structures;
    assert!(touched.starts.is_empty());
    assert_eq!(touched.references.get(&id), Some(&BTreeSet::from([column])));
}

fn normal_dimensions() -> Vec<(ResourceKeyBuf<DimensionKey>, DimensionEntry)> {
    let registries = test_registries();
    let presets = registries.registry::<WorldPreset>().unwrap();
    let normal = presets
        .get(
            presets
                .by_name(&ResourceLocationBuf::read("minecraft:normal").unwrap())
                .unwrap(),
        )
        .unwrap();
    bake(&normal.dimensions, registries).unwrap()
}

fn normal_plans(
    structures: impl Fn(&str) -> StructureGeneration,
) -> BTreeMap<ResourceLocationBuf, DimensionWorldgen> {
    let registries = test_registries();
    let world_structures = WorldStructures::freeze(registries, blocks(), &template_files).unwrap();
    let mut app = App::new();
    register_pack_sources(
        &mut app,
        &PackRoots {
            assets: String::new(),
            vanilla: installed_vanilla().unwrap().clone(),
        },
        &PackLayering {
            local_packs: Vec::new(),
            builtin: mcrs_minecraft_worldgen_builtin::asset,
        },
    );
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            watch_for_changes_override: Some(false),
            ..AssetPlugin::default()
        },
    ))
    .insert_resource(CurrentRegistries::new(registries.clone()))
    .insert_resource(Blocks(Arc::clone(&blocks().0)))
    .insert_resource(Baked::new(world_structures))
    .add_plugins((HeightmapPredicatesPlugin, NoiseWorldgenPlugin::default()));
    app.finish();
    normal_dimensions()
        .into_iter()
        .map(|(key, entry)| {
            let config = registries
                .registry::<DimensionTypeFile>()
                .and_then(|types| types.get(entry.dimension_type))
                .map(DimensionTypeConfig::of)
                .unwrap();
            let recipe = DimensionRecipe {
                dimension_type: entry.dimension_type,
                generator: entry.generator,
                seed: 7,
                structures: structures(key.as_str()),
            };
            let build = DimensionBuild {
                dimension: &key,
                type_config: config,
                has_sky_light: false,
                has_fast_lava: false,
            };
            plan(&recipe, &build, app.world_mut()).unwrap();
            let worldgen = app
                .world_mut()
                .remove_resource::<NoisePlan>()
                .unwrap()
                .worldgen;
            (key.location().clone(), worldgen)
        })
        .collect()
}

#[test]
fn each_noise_dimension_plans_with_the_biomes_of_its_own_generator() {
    let plans = normal_plans(|_| StructureGeneration::On);
    let mut buffers = BiomeBuffers::default();
    let mut checked = 0;
    for (key, entry) in &normal_dimensions() {
        let ChunkGenerator::Noise(generator) = &entry.generator else {
            continue;
        };
        let worldgen = plans
            .get(key.location())
            .unwrap_or_else(|| panic!("{} has no plan", key.location()));
        let router = &worldgen.terrain.terrain.router;
        let held = &worldgen.terrain.program.biomes;
        let own = column_biomes(&generator.biome_source);
        for quart in [(0, 16, 0), (300, 0, -900), (-4000, 10, 2500), (17000, 4, 9)] {
            let quart = QuartPos::new(quart.0, quart.1, quart.2);
            assert_eq!(
                held.source_biome_at(router, buffers.workspace(), quart),
                own.source_biome_at(router, buffers.workspace(), quart),
                "{} samples another dimension's biomes at {quart:?}",
                key.location()
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 3, "the normal preset has three noise dimensions");
    let block_of = |name: &str| {
        let router = &plans[&ResourceLocationBuf::read(name).unwrap()]
            .terrain
            .terrain
            .router;
        (router.default_block_state, router.default_fluid_state)
    };
    assert_ne!(
        block_of("minecraft:overworld"),
        block_of("minecraft:the_nether"),
        "the overworld and the nether were given the same terrain block and fluid"
    );
}

#[test]
fn the_nether_places_the_same_structures_when_the_other_dimensions_place_none() {
    let nether = ResourceLocationBuf::read("minecraft:the_nether").unwrap();
    let bastion = ResourceLocationBuf::read("minecraft:bastion_remnant").unwrap();
    let every = normal_plans(|_| StructureGeneration::On)[&nether].clone();
    let others_off = normal_plans(|key| {
        if key == nether.as_str() {
            StructureGeneration::On
        } else {
            StructureGeneration::Off
        }
    });
    let alone = others_off[&nether].clone();
    assert!(
        others_off
            .iter()
            .filter(|(dimension, _)| **dimension != nether)
            .all(|(_, plan)| plan.decoration.structures.live.is_empty())
    );

    let index = &every.structures;
    let (site, _) = index
        .locate(IVec3::ZERO, &[index.structure_named(&bastion).unwrap()])
        .unwrap();
    let centre = ColumnPos::new(site.x >> 4, site.z >> 4);
    let corners = [
        ColumnPos::new(centre.x - 1, centre.z - 1),
        ColumnPos::new(centre.x + 1, centre.z + 1),
    ];
    let columns = |ctx: DimensionWorldgen| run_oracle(&Dimension { ctx, centre }, &corners);
    let placed = columns(every.clone());
    assert_eq!(placed, columns(alone));
    let bricks = resolve(&parse_state("minecraft:polished_blackstone_bricks"));
    assert!(
        placed
            .values()
            .flatten()
            .flatten()
            .any(|state| *state == bricks)
    );
}

fn assert_no_column_generated_again(
    stage: &GenerationStage,
    answers: &BTreeMap<ColumnPos, usize>,
    done: Stage,
) {
    let again: Vec<_> = answers.iter().filter(|(_, count)| **count != 1).collect();
    assert!(
        again.is_empty(),
        "columns generated again while their first answer exists (column, count): {again:?}"
    );
    let unanswered: Vec<ColumnPos> = stage
        .store
        .stages()
        .filter(|&(col, at)| at >= done && !answers.contains_key(&col))
        .map(|(col, _)| col)
        .collect();
    assert!(
        unanswered.is_empty(),
        "columns that reached the top of the ladder with no answer: {unanswered:?}"
    );
}

#[test]
fn a_view_that_leaves_and_returns_gets_each_column_as_the_area_generator_makes_it() {
    let settled = 10_000;
    let walk: Vec<(i32, usize)> = (0..8)
        .chain((1..8).rev())
        .map(|x| (x, 10))
        .chain([(0, settled)])
        .collect();
    let jump: Vec<(i32, usize)> = [(0, 10), (1, 10), (2, 10), (3, 10), (64, settled)]
        .into_iter()
        .chain([(3, 10), (2, 10)].into_iter().cycle().take(16))
        .chain([(1, 10), (0, settled)])
        .collect();
    let serial = pool(1);
    for (consumer, path) in [(Consumer::ModernOre, walk), (MINESHAFT, jump)] {
        let spawner = leave_and_return(consumer, &path, serial);
        assert!(
            consumer != MINESHAFT || spawner,
            "the mineshaft's spawner did not reach any stored column"
        );
    }
}

fn expected_references(dim: &Dimension, col: ColumnPos) -> BTreeMap<String, BTreeSet<ColumnPos>> {
    let index = &dim.ctx.structures;
    let mut references: BTreeMap<String, BTreeSet<ColumnPos>> = BTreeMap::new();
    for (start_column, start) in index.starts_reaching(col) {
        if let Some(structure) = index.structure(start.structure) {
            references
                .entry(structure.id.to_string())
                .or_default()
                .insert(start_column);
        }
    }
    references
}

fn leave_and_return(consumer: Consumer, path: &[(i32, usize)], pool: &'static TaskPool) -> bool {
    let dim = fill_context(consumer);
    let ctx = &dim.ctx;
    assert!(
        ctx.decoration.rung_count() > 0,
        "the neighbours of a column feed it"
    );
    let rungs = ctx.decoration.rung_count();
    let mut stage = stage_covering_elsewhere(ctx, pool);
    let mut end = InlineEnd::new();
    let distance = 2;
    let origin = dim.centre;
    let view = |x: i32| ChunkTrackingView {
        center: ColumnPos::new(origin.x + x, origin.z),
        distance: distance as u8,
        section_rows: 1,
    };
    let in_view = |x: i32| {
        (x - distance..=x + distance).flat_map(move |cx| {
            (-distance..=distance).map(move |cz| ColumnPos::new(origin.x + cx, origin.z + cz))
        })
    };
    let mut generated: BTreeMap<ColumnPos, BTreeMap<i32, ChunkBlocks>> = BTreeMap::new();
    let mut failed = Vec::new();
    let mut answers: BTreeMap<ColumnPos, usize> = BTreeMap::new();
    let mut unlike_references = Vec::new();
    let mut cave_spider_spawner = false;
    let mut asked = BTreeSet::new();
    for (at, &(x, iterations)) in path.iter().enumerate() {
        stage.receive(GenerationInput::Views {
            views: vec![view(x)],
            coverage: Vec::new(),
        });
        for col in in_view(x) {
            if !generated.contains_key(&col) {
                asked.insert(col);
                stage.receive(view_want(col));
            }
        }
        for _ in 0..iterations {
            for answer in end.step(&mut stage) {
                let column = answer.column;
                match answer.outcome {
                    GenerationOutcome::Failed => failed.push((at, column)),
                    GenerationOutcome::Abandoned => {}
                    GenerationOutcome::Generated(stored) => {
                        *answers.entry(column).or_default() += 1;
                        let references: BTreeMap<String, BTreeSet<ColumnPos>> = stored
                            .structures
                            .references
                            .iter()
                            .map(|(id, starts)| (id.to_string(), starts.clone()))
                            .collect();
                        if references != expected_references(&dim, column) {
                            unlike_references.push((at, column));
                        }
                        cave_spider_spawner |= stored.block_entities.iter().any(|entity| {
                            matches!(
                                TypedBlockEntity::from_compound(entity.saved()),
                                Ok(TypedBlockEntity::MobSpawner { spawn_data: Some(data), .. })
                                    if data.entity.get_str("id").as_deref() == Some("minecraft:cave_spider")
                            )
                        });
                        let rows = (stored.min_section_y..)
                            .zip(stored.sections)
                            .map(|(y, section)| (y, section.blocks));
                        generated.entry(column).or_default().extend(rows);
                    }
                }
            }
            if !block_on(end.wait(&mut stage)) && !stage.has_work() {
                break;
            }
        }
    }
    let unasked: Vec<&ColumnPos> = answers.keys().filter(|col| !asked.contains(col)).collect();
    assert!(
        unasked.is_empty(),
        "{consumer:?}: columns generated that no view asked for: {unasked:?}"
    );
    assert!(
        failed.is_empty(),
        "{consumer:?}: failed (move, column): {failed:?}"
    );
    assert!(
        unlike_references.is_empty(),
        "{consumer:?}: structure references unlike the index (move, column): {unlike_references:?}"
    );
    let done = top_of_ladder(rungs);
    assert_no_column_generated_again(&stage, &answers, done);
    let (back, _) = path.last().copied().unwrap();
    assert!(
        in_view(back).all(|col| generated.contains_key(&col)),
        "{consumer:?}: every column of the last view is generated"
    );
    assert_agrees_with_the_area_generator(&dim, &generated, consumer);
    cave_spider_spawner
}

fn assert_agrees_with_the_area_generator(
    dim: &Dimension,
    generated: &BTreeMap<ColumnPos, BTreeMap<i32, ChunkBlocks>>,
    consumer: Consumer,
) {
    let layout = dim.ctx.terrain.layout;
    let delivered: Vec<ColumnPos> = generated.keys().copied().collect();
    let got = region_of(layout, &delivered, generated);
    let mut oracle = Region::new();
    for cluster in delivered.chunk_by(|a, b| b.x - a.x <= 1) {
        oracle.extend(run_oracle(dim, cluster));
    }
    oracle.retain(|col, _| generated.contains_key(col));
    assert_eq!(
        oracle.len(),
        delivered.len(),
        "{consumer:?}: the oracle covers each delivered column"
    );
    let mut census = Census::default();
    census.take(&oracle, &got, "leave and return");
    assert!(
        census.differ.is_empty(),
        "{consumer:?}: {} of {} blocks differ: {:?}\nfirst {:?}",
        census.total(),
        census.compared,
        census.differ,
        census.first
    );
}

#[test]
fn a_started_column_is_delivered_before_the_fills_of_the_columns_wanted_after_it() {
    let dim = fill_context(Consumer::ModernOre);
    let radius = 7;
    let wanted: Vec<ColumnPos> = region_columns(radius)
        .into_iter()
        .map(|col| ColumnPos::new(col.x + dim.centre.x, col.z + dim.centre.z))
        .collect();
    let first = ColumnPos::new(dim.centre.x + radius, dim.centre.z + radius);
    let mut stage = GenerationStage::new(pool(2), dim.ctx.terrain.layout.section_ys());
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(dim.ctx.clone())));
    stage.receive(view_want(first));
    let reach = stage.fill_reach();
    let mut answers = Vec::new();
    while !first
        .square(reach)
        .all(|col| stage.store.stage(col).is_some())
    {
        answers.extend(end.step(&mut stage).map(|answer| answer.column));
        if !stage.has_work() {
            assert!(
                block_on(end.wait(&mut stage)),
                "the pool ran dry before the fills of the first column started"
            );
        }
    }
    assert!(
        answers.is_empty(),
        "the first column was delivered before all its fills started"
    );

    for &col in wanted.iter().filter(|&&col| col != first) {
        stage.receive(view_want(col));
    }
    let unstaged = loop {
        answers.extend(end.step(&mut stage).map(|answer| answer.column));
        if answers.contains(&first) {
            break wanted
                .iter()
                .filter(|col| stage.store.stage(**col).is_none())
                .count();
        }
        if !stage.has_work() {
            assert!(
                block_on(end.wait(&mut stage)),
                "the pool ran dry before the first column was delivered"
            );
        }
    };
    assert!(
        unstaged > 0,
        "the first column was delivered only after every column wanted after it started its fill"
    );
}

fn settle(stage: &mut GenerationStage, end: &mut InlineEnd<GenerationStage>) {
    loop {
        let _ = end.step(stage).count();
        if !stage.has_work() && !block_on(end.wait(stage)) {
            return;
        }
    }
}

#[test]
fn a_column_wanted_again_without_its_blocks_climbs_past_a_gap_in_its_neighbours() {
    let dim = fill_context(MINESHAFT);
    assert_eq!(
        dim.ctx.decoration.rung_count(),
        2,
        "a neighbour two columns away has to climb"
    );
    let mut stage = stage_covering_elsewhere(&dim.ctx, pool(1));
    let mut end = InlineEnd::new();
    let tile = fill_group_span(dim.centre);
    let along = |x: i32| ColumnPos::new(tile.min_x + x, tile.min_z + 1);
    let [buried, missing, standing, gap, beyond] = [2, 3, 4, 5, 8].map(along);
    for col in buried.square(1) {
        stage.receive(view_want(col));
    }
    settle(&mut stage, &mut end);
    assert_eq!(stage.store.stage(buried), Some(Stage::Delivered));
    assert!(
        stage.store.merged(buried).is_none(),
        "the blocks of a column between delivered neighbours stay staged"
    );

    stage.evict(missing);
    stage.evict(standing);
    settle(&mut stage, &mut end);
    stage.receive(view_want(beyond));
    settle(&mut stage, &mut end);
    stage.evict(gap);
    settle(&mut stage, &mut end);
    assert_eq!(
        [missing, standing, gap].map(|col| stage.store.stage(col)),
        [None, Some(Stage::Filled), None],
        "a filled column stands between two missing ones"
    );

    stage.receive(GenerationInput::Centres(vec![along(20)]));
    generate_one(&mut stage, &mut end, buried);
}

const WANTED_REACH: i32 = 2;

struct RandomWants<'a> {
    seed: u64,
    dim: &'a Dimension,
    oracle: &'a Region,
    random: XoroshiroRandom,
    stage: GenerationStage,
    end: InlineEnd<GenerationStage>,
    outstanding: BTreeMap<ColumnPos, usize>,
    covered: BTreeSet<ColumnPos>,
    without_blocks: usize,
}

impl<'a> RandomWants<'a> {
    fn new(dim: &'a Dimension, oracle: &'a Region, pool: &'static TaskPool, seed: u64) -> Self {
        let mut stage = GenerationStage::new(pool, dim.ctx.terrain.layout.section_ys());
        stage.receive(GenerationInput::Context(Box::new(dim.ctx.clone())));
        Self {
            seed,
            dim,
            oracle,
            random: XoroshiroRandom::new(seed),
            stage,
            end: InlineEnd::new(),
            outstanding: BTreeMap::new(),
            covered: BTreeSet::new(),
            without_blocks: 0,
        }
    }

    fn below(&mut self, bound: usize) -> usize {
        self.random.next_u32_bound(bound as u32) as usize
    }

    fn column_within(&mut self, reach: i32) -> ColumnPos {
        let mut offset = || self.random.next_int_between_inclusive(-reach, reach);
        let (x, z) = (offset(), offset());
        ColumnPos::new(self.dim.centre.x + x, self.dim.centre.z + z)
    }

    fn want(&mut self, column: ColumnPos, pin: GenerationPin) {
        if self.stage.priority_index.contains_key(&column) {
            return;
        }
        *self.outstanding.entry(column).or_default() += 1;
        self.stage.receive(GenerationInput::Want { column, pin });
    }

    fn act(&mut self) {
        match self.below(20) {
            0..=9 => {
                let lost = self.dim.centre.square(WANTED_REACH).find(|&col| {
                    self.stage.store.stage(col) == Some(Stage::Delivered)
                        && self.stage.store.merged(col).is_none()
                });
                let column = match lost.filter(|_| self.below(2) == 0) {
                    Some(column) => column,
                    None => self.column_within(WANTED_REACH),
                };
                self.without_blocks += usize::from(lost == Some(column));
                let pin = [GenerationPin::View, GenerationPin::Ticket][self.below(2)];
                self.want(column, pin);
            }
            10 => {
                let centre = self.column_within(12);
                self.stage.receive(GenerationInput::Centres(vec![centre]));
            }
            11 => {
                let bound = [0, 1, 3, 9, 40, 120, 400][self.below(7)];
                self.stage.bound_releasable(bound);
            }
            12 | 13 => {
                let column = self.column_within(WANTED_REACH + self.stage.fill_reach());
                if self.stage.store.stage(column).is_some() && !self.stage.is_in_flight(column) {
                    self.stage.evict(column);
                }
            }
            14 => {
                let column = self.column_within(WANTED_REACH);
                let change = if self.covered.remove(&column) {
                    ColumnCoverage::Left(column)
                } else {
                    self.covered.insert(column);
                    ColumnCoverage::Entered(column)
                };
                self.stage.receive(GenerationInput::Views {
                    views: Vec::new(),
                    coverage: vec![change],
                });
            }
            15..=18 => {
                let centre = self.column_within(WANTED_REACH - 1);
                for column in centre.square(1) {
                    self.want(column, GenerationPin::Ticket);
                }
            }
            _ => {
                let centre = self.column_within(5);
                self.stage.receive(GenerationInput::Views {
                    views: vec![ChunkTrackingView {
                        center: ColumnPos::new(centre.x, centre.z),
                        distance: 1,
                        section_rows: 1,
                    }],
                    coverage: Vec::new(),
                });
            }
        }
    }

    fn step(&mut self) {
        if self.stage.workers() == 1 {
            while block_on(self.end.wait(&mut self.stage)) {}
        }
        let Self {
            seed,
            dim,
            oracle,
            stage,
            end,
            outstanding,
            ..
        } = self;
        for answer in end.step(stage) {
            let column = answer.column;
            if let Some(count) = outstanding.get_mut(&column) {
                *count = count.saturating_sub(1);
            }
            match answer.outcome {
                GenerationOutcome::Abandoned => continue,
                GenerationOutcome::Failed => panic!("seed {seed}: {column:?} failed"),
                GenerationOutcome::Generated(_) => {}
            }
            let rows = generated_blocks(answer).expect("a generated column carries its blocks");
            let generated = BTreeMap::from([(column, rows)]);
            let got = region_of(dim.ctx.terrain.layout, &[column], &generated);
            assert!(
                got[&column] == oracle[&column],
                "seed {seed}: {column:?} is unlike the column of the area generator"
            );
        }
        assert_eq!(
            stage.stranded(),
            None,
            "seed {seed}: nothing dispatches a column that a wanted one waits for"
        );
    }

    fn run(mut self, rounds: usize) -> usize {
        for _ in 0..rounds {
            for _ in 0..self.below(4) {
                self.act();
            }
            self.step();
            for _ in 0..self.below(12) {
                block_on(self.end.wait(&mut self.stage));
                self.step();
            }
        }
        loop {
            self.step();
            if !self.stage.has_work() && !block_on(self.end.wait(&mut self.stage)) {
                break;
            }
        }
        let seed = self.seed;
        let unanswered: Vec<_> = self.outstanding.iter().filter(|(_, n)| **n > 0).collect();
        assert!(
            unanswered.is_empty(),
            "seed {seed}: wanted columns without an answer: {unanswered:?}"
        );
        assert!(self.stage.is_idle(), "seed {seed}: the stage is not idle");
        self.without_blocks
    }
}

fn assert_random_wants_are_answered(seeds: std::ops::Range<u64>, rounds: usize) {
    let dim = fill_context(MINESHAFT);
    assert!(
        dim.ctx.decoration.rung_count() > 1,
        "a neighbour of a neighbour has to climb"
    );
    let area: Vec<ColumnPos> = dim.centre.square(WANTED_REACH).collect();
    let oracle = run_oracle(&dim, &area);
    let pools = [pool(1), pool(3)];
    let without_blocks: usize = seeds
        .map(|seed| {
            let pool = pools[seed as usize % pools.len()];
            RandomWants::new(&dim, &oracle, pool, seed).run(rounds)
        })
        .sum();
    assert!(
        without_blocks > 0,
        "no history wanted a delivered column again after its blocks went"
    );
}

#[test]
fn each_want_is_answered_whatever_was_evicted_dropped_or_reordered() {
    assert_random_wants_are_answered(4..6, 80);
}
