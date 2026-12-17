use crate::generation_input::GenerationInput;
use crate::generation_stage::{GenerationStage, InFlightStage, SchedulerConfig, top_of_ladder};
use bevy_tasks::block_on;
use mcrs_engine_link::{InlineEnd, Link, Placement, Stage as _};
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_biome::source::MultiNoiseBiomeSource;
use mcrs_minecraft_chunk::{ChunkBlocks, VoxelId};
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome, GenerationPin};
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_generator::generate_area;
use mcrs_minecraft_worldgen_generator_fixtures::column_plans::{plan_alone, starts_alone};
use mcrs_minecraft_worldgen_generator_fixtures::ladder::{
    Column, Consumer, Dimension, Region, decode, fill_context, region_columns,
};
use mcrs_minecraft_worldgen_generator_fixtures::surface::{
    fill_context as surface_fill_context, overworld_biome_registry, overworld_material_router,
};
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_staging::{ColumnBlocks, PlaceBuffers, run_region};
use mcrs_minecraft_worldgen_staging::{FilledSnapshot, RegionSnapshots, Stage, region_column};
use mcrs_minecraft_worldgen_terrain::{FillGroup, FillWorker, fill_pooled};
use mcrs_voxel::ColumnPos;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;
use std::sync::Arc;

fn stored(answer: GenerationAnswer) -> Option<StoredColumn> {
    match answer.outcome {
        GenerationOutcome::Generated(stored) => Some(*stored),
        GenerationOutcome::Missing | GenerationOutcome::Failed => None,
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
    in_flight: usize,
    batch: usize,
    order: Order,
    evict: Evict,
}

fn machine_parallelism() -> usize {
    SchedulerConfig::default().max_in_flight
}

fn default_batch() -> usize {
    SchedulerConfig::default().max_dispatch_per_pass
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
    let mut stage = GenerationStage::new(
        SchedulerConfig {
            max_in_flight: drive.in_flight,
            max_dispatch_per_pass: drive.batch,
            ..Default::default()
        },
        layout.section_ys(),
    );
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(dim.ctx.clone())));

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
        let ended = end.wait(&mut stage);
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
                                .get_cell(index & 15, index >> 8, (index >> 4) & 15)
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
            in_flight: 1,
            batch: 1,
            order: Order::Spiral,
            evict: Evict::Never,
        },
        Drive {
            in_flight: 2,
            batch: 1,
            order: Order::RowMajor,
            evict: Evict::Never,
        },
        Drive {
            in_flight: machine_parallelism(),
            batch: default_batch(),
            order: Order::Spiral,
            evict: Evict::Never,
        },
        Drive {
            in_flight: machine_parallelism(),
            batch: default_batch(),
            order: Order::RowMajor,
            evict: Evict::OnTicks,
        },
        Drive {
            in_flight: 2,
            batch: default_batch(),
            order: Order::Shuffled(0x5EED),
            evict: Evict::OnTicks,
        },
        Drive {
            in_flight: machine_parallelism(),
            batch: 1,
            order: Order::Shuffled(7),
            evict: Evict::OnTicks,
        },
        Drive {
            in_flight: 1,
            batch: 1,
            order: Order::RowMajor,
            evict: Evict::UnderARun,
        },
        Drive {
            in_flight: 2,
            batch: default_batch(),
            order: Order::Shuffled(0xD317A),
            evict: Evict::UnderARun,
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
                ctx.decoration.survive_rules(),
                ctx.decoration.world_states(),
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

const OUTPOST: Consumer = Consumer::Structure {
    id: "minecraft:pillager_outpost",
    biome: "minecraft:plains",
};

const DESERT_PYRAMID: Consumer = Consumer::Structure {
    id: "minecraft:desert_pyramid",
    biome: "minecraft:desert",
};

const BURIED_TREASURE: Consumer = Consumer::Structure {
    id: "minecraft:buried_treasure",
    biome: "minecraft:beach",
};

const FORTRESS: Consumer = Consumer::Structure {
    id: "minecraft:fortress",
    biome: "minecraft:nether_wastes",
};

const SHIPWRECK: Consumer = Consumer::Structure {
    id: "minecraft:shipwreck",
    biome: "minecraft:deep_frozen_ocean",
};

const OCEAN_RUIN: Consumer = Consumer::Structure {
    id: "minecraft:ocean_ruin_cold",
    biome: "minecraft:frozen_ocean",
};

const JUNGLE_TEMPLE: Consumer = Consumer::Structure {
    id: "minecraft:jungle_pyramid",
    biome: "minecraft:jungle",
};

const RUINED_PORTAL: Consumer = Consumer::Structure {
    id: "minecraft:ruined_portal",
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

const IGLOO: Consumer = Consumer::Structure {
    id: "minecraft:igloo",
    biome: "minecraft:snowy_plains",
};

const NETHER_FOSSIL: Consumer = Consumer::Structure {
    id: "minecraft:nether_fossil",
    biome: "minecraft:soul_sand_valley",
};

const STRONGHOLD: Consumer = Consumer::Structure {
    id: "minecraft:stronghold",
    biome: "minecraft:plains",
};

const SWAMP_HUT: Consumer = Consumer::Structure {
    id: "minecraft:swamp_hut",
    biome: "minecraft:swamp",
};

const END_CITY: Consumer = Consumer::Structure {
    id: "minecraft:end_city",
    biome: "minecraft:end_highlands",
};

const MANSION: Consumer = Consumer::Structure {
    id: "minecraft:mansion",
    biome: "minecraft:dark_forest",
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
    if consumer != OUTPOST
        && consumer != DESERT_PYRAMID
        && consumer != BURIED_TREASURE
        && consumer != FORTRESS
        && consumer != SHIPWRECK
        && consumer != OCEAN_RUIN
        && consumer != JUNGLE_TEMPLE
        && consumer != MONUMENT
        && consumer != MINESHAFT
        && consumer != IGLOO
        && consumer != STRONGHOLD
        && consumer != SWAMP_HUT
        && consumer != END_CITY
        && consumer != MANSION
    {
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
    let mut link = Link::new(
        GenerationStage::new(
            SchedulerConfig {
                max_in_flight: 64,
                max_dispatch_per_pass: 64,
                num_threads: NonZeroUsize::new(2).unwrap(),
            },
            rows.clone(),
        ),
        placement,
    );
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
                got.get_cell(x, ly, z).map(VoxelId::from),
                want.0.get_cell(x, ly, z),
                "{placement:?}: section {y} diverged at ({x}, {ly}, {z})"
            );
        }
    }
}

#[test]
fn a_fill_on_a_busy_pool_takes_the_owed_columns_of_its_square() {
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;

    let ctx = bare_fill_context(Arc::new(build_beta_router().unwrap()));
    let square: Vec<ColumnPos> = (4..8)
        .flat_map(|x| (-8..-4).map(move |z| ColumnPos::new(x, z)))
        .collect();
    for (num_threads, filling) in [(1, 16), (64, 2)] {
        let num_threads = NonZeroUsize::new(num_threads).unwrap();
        let mut stage = GenerationStage::new(
            SchedulerConfig {
                max_in_flight: 2,
                max_dispatch_per_pass: 2,
                num_threads,
            },
            ctx.terrain.layout.section_ys(),
        );
        let mut end = InlineEnd::new();
        stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
        for &col in &square {
            stage.receive(view_want(col));
        }
        stage.receive(view_want(ColumnPos::new(8, -8)));
        assert_eq!(
            end.step(&mut stage).count(),
            0,
            "no column is generated yet"
        );

        let mut started: Vec<(i32, i32)> = stage
            .in_flight
            .iter()
            .filter_map(|stage| match stage {
                InFlightStage::Column(col) => Some((col.x, col.z)),
                InFlightStage::Plan(_) => None,
            })
            .collect();
        started.sort_unstable();
        started.dedup();
        let mut expected: Vec<(i32, i32)> = square.iter().map(|col| (col.x, col.z)).collect();
        expected.sort_unstable();
        assert_eq!(started.len(), filling, "{num_threads} threads");
        assert!(
            started.iter().all(|col| expected.contains(col)),
            "{num_threads} threads: {started:?} are columns of the square"
        );
    }
}

#[test]
fn a_column_that_left_every_view_is_abandoned() {
    let mut link = Link::new(
        GenerationStage::new(SchedulerConfig::default(), 0..1),
        Placement::Inline,
    );
    let stale = ColumnPos::new(100, 100);
    want(&mut link, stale);
    link.send(GenerationInput::Views(vec![ChunkTrackingView {
        center: mcrs_voxel::SectionPos::new(0, 0, 0),
        distance: 2,
        vert_distance: 8,
        min_section_y: i32::MIN,
        max_section_y: i32::MAX,
    }]));
    block_on(link.answered());
    let abandoned: Vec<ColumnPos> = link
        .outputs()
        .filter(|answer| matches!(answer.outcome, GenerationOutcome::Missing))
        .map(|answer| answer.column)
        .collect();
    assert_eq!(abandoned, [stale], "a stale column is dropped");
}

#[test]
fn a_column_wanted_outside_every_view_after_the_views_arrived_is_generated() {
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;

    let ctx = bare_fill_context(Arc::new(build_beta_router().unwrap()));
    let mut stage = GenerationStage::new(
        SchedulerConfig {
            max_in_flight: 64,
            max_dispatch_per_pass: 64,
            num_threads: NonZeroUsize::new(2).unwrap(),
        },
        ctx.terrain.layout.section_ys(),
    );
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
    stage.receive(GenerationInput::Views(vec![ChunkTrackingView {
        center: mcrs_voxel::SectionPos::new(100, 0, 100),
        distance: 2,
        vert_distance: 8,
        min_section_y: i32::MIN,
        max_section_y: i32::MAX,
    }]));
    let col = ColumnPos::new(0, 0);
    stage.receive(view_want(col));
    let mut answered = false;
    for _ in 0..10_000 {
        answered |= end.step(&mut stage).any(|answer| {
            answer.column == col && matches!(answer.outcome, GenerationOutcome::Generated(_))
        });
        if answered || !end.wait(&mut stage) {
            break;
        }
    }
    assert!(answered, "a wanted column is generated outside every view");
}

#[test]
fn a_fill_that_finishes_outside_every_view_is_not_staged() {
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;

    let ctx = bare_fill_context(Arc::new(build_beta_router().unwrap()));
    let mut stage = GenerationStage::new(
        SchedulerConfig {
            max_in_flight: 1,
            max_dispatch_per_pass: 1,
            num_threads: NonZeroUsize::new(1).unwrap(),
        },
        ctx.terrain.layout.section_ys(),
    );
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
    let col = ColumnPos::new(0, 0);
    stage.receive(view_want(col));
    assert_eq!(
        end.step(&mut stage).count(),
        0,
        "no column is generated yet"
    );
    assert!(stage.is_in_flight(col), "the fill of the column started");

    stage.receive(GenerationInput::Views(vec![ChunkTrackingView {
        center: mcrs_voxel::SectionPos::new(100, 0, 100),
        distance: 2,
        vert_distance: 8,
        min_section_y: i32::MIN,
        max_section_y: i32::MAX,
    }]));
    while !stage.in_flight.is_empty() {
        end.wait(&mut stage);
        let _ = end.step(&mut stage).count();
    }
    assert_eq!(
        stage.store.stage(col),
        None,
        "the fill of a column that left every view is not staged"
    );
}

#[test]
fn a_column_pinned_by_a_ticket_is_generated_while_a_view_crosses_the_abandon_line() {
    let ctx = fill_context(Consumer::ModernOre).ctx;
    assert!(
        ctx.decoration.rung_count() > 0,
        "the neighbours of the column feed it"
    );
    for centers in [[0, 1_000], [1_000, 2_000]] {
        let mut stage = GenerationStage::new(
            SchedulerConfig {
                max_in_flight: 1,
                max_dispatch_per_pass: 1,
                num_threads: NonZeroUsize::new(1).unwrap(),
            },
            ctx.terrain.layout.section_ys(),
        );
        let mut end = InlineEnd::new();
        stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
        let col = ColumnPos::new(0, 0);
        let view = |center: i32| ChunkTrackingView {
            center: mcrs_voxel::SectionPos::new(center, 0, center),
            distance: 2,
            vert_distance: 8,
            min_section_y: i32::MIN,
            max_section_y: i32::MAX,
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
            stage.receive(GenerationInput::Views(vec![view(center)]));
            for answer in end.step(&mut stage) {
                assert_eq!(
                    answer.column, col,
                    "{centers:?}: only the pinned column is wanted"
                );
                match answer.outcome {
                    GenerationOutcome::Generated(_) => generated = true,
                    GenerationOutcome::Missing | GenerationOutcome::Failed => {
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
            end.wait(&mut stage);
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
        let mut stage = GenerationStage::new(
            SchedulerConfig {
                max_in_flight: 1,
                max_dispatch_per_pass: 1,
                num_threads: NonZeroUsize::new(1).unwrap(),
            },
            rows,
        );
        let mut end = InlineEnd::new();
        stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
        let col = ColumnPos::new(i32::MAX / 16, 0);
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
                if !end.wait(&mut stage) && !stage.has_work() {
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
    let mut stage = GenerationStage::new(
        SchedulerConfig {
            max_in_flight: 1,
            max_dispatch_per_pass: 1,
            num_threads: NonZeroUsize::new(1).unwrap(),
        },
        ctx.terrain.layout.section_ys(),
    );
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
            GenerationOutcome::Missing | GenerationOutcome::Failed => Err(answer.column),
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
            end.wait(&mut stage) || stage.has_work(),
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
fn a_column_answered_after_its_view_jumped_away_leaves_nothing_staged() {
    let dim = fill_context(Consumer::ModernOre);
    let ctx = &dim.ctx;
    assert!(
        ctx.decoration.rung_count() > 0,
        "the neighbours of the column feed it"
    );
    let done = top_of_ladder(ctx.decoration.rung_count());
    let mut stage = GenerationStage::new(
        SchedulerConfig {
            max_in_flight: 1,
            max_dispatch_per_pass: 1,
            num_threads: NonZeroUsize::new(1).unwrap(),
        },
        ctx.terrain.layout.section_ys(),
    );
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
    let view = |x: i32| {
        vec![ChunkTrackingView {
            center: mcrs_voxel::SectionPos::new(x, 0, dim.centre.z),
            distance: 2,
            vert_distance: 8,
            min_section_y: i32::MIN,
            max_section_y: i32::MAX,
        }]
    };
    let col = dim.centre;
    stage.receive(GenerationInput::Views(view(col.x)));
    stage.receive(view_want(col));
    let mut jumped = false;
    let mut generated = false;
    for _ in 0..10_000 {
        generated |= end.step(&mut stage).any(|answer| {
            answer.column == col && matches!(answer.outcome, GenerationOutcome::Generated(_))
        });
        let waited = end.wait(&mut stage);
        if !jumped
            && stage
                .store
                .stage(col)
                .is_some_and(|at| at >= done && at != Stage::Delivered)
        {
            stage.receive(GenerationInput::Views(view(col.x + 1_000)));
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
    let staged: Vec<(ColumnPos, Stage)> = stage.store.stages().collect();
    assert!(
        staged.is_empty(),
        "staging holds columns that no view and no want reach: {staged:?}"
    );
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
    palette.0.for_each(|state| states.push(state));
    assert!(
        states[..256].iter().all(|state| *state == bedrock),
        "the bottom of the world is open: the material rules never ran over this dispatch"
    );
}

#[test]
fn a_fixed_source_stores_the_ids_the_loader_numbered_its_biomes_with() {
    use mcrs_minecraft_biome::source::BiomeSource;
    use mcrs_minecraft_registries::{Named, Resolve, Resolver};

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
    let desert = Resolver::id::<Biome>(
        &registries,
        &ResourceKeyBuf::from_location(ResourceLocationBuf::read("minecraft:desert").unwrap()),
    )
    .expect("the loader holds desert")
    .narrow::<u8>()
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
            assert_eq!(biomes.get_cell(x, y, z), Some(desert));
            cells += 1;
        }
    }
    assert!(cells > 0, "the column stored no biome cell");
}

#[test]
fn the_parallel_ladder_generates_ores_that_write_across_columns() {
    let drive = Drive {
        in_flight: 2,
        batch: default_batch(),
        order: Order::Shuffled(0xD317A),
        evict: Evict::UnderARun,
    };
    assert_region_agrees(Consumer::ModernOre, 1, &[drive]);
}

mod exhaustive {
    use super::*;

    #[test]
    fn the_parallel_ladder_generates_the_oracle_region() {
        for consumer in [
            Consumer::BetaOre,
            Consumer::ModernOre,
            Consumer::Tree,
            Consumer::Corpus,
            VILLAGE,
            OUTPOST,
            DESERT_PYRAMID,
            BURIED_TREASURE,
            FORTRESS,
            SHIPWRECK,
            OCEAN_RUIN,
            JUNGLE_TEMPLE,
            RUINED_PORTAL,
            MONUMENT,
            MINESHAFT,
            IGLOO,
            NETHER_FOSSIL,
            STRONGHOLD,
            SWAMP_HUT,
            END_CITY,
            MANSION,
        ] {
            assert_region_agrees(consumer, 1, &small_drives());
        }
    }

    #[test]
    fn the_parallel_ladder_generates_the_large_oracle_region() {
        for consumer in [
            Consumer::BetaOre,
            Consumer::ModernOre,
            Consumer::Tree,
            Consumer::Corpus,
            VILLAGE,
        ] {
            assert_region_agrees(consumer, 3, &small_drives());
        }
    }
}

#[test]
fn a_generated_mineshaft_leaves_its_cave_spider_spawner_in_a_stored_column() {
    use mcrs_minecraft_block_entity::GeneratedBlockEntity;

    let dim = fill_context(MINESHAFT);
    let mut link = Link::new(
        GenerationStage::new(
            SchedulerConfig::default(),
            dim.ctx.terrain.layout.section_ys(),
        ),
        Placement::Inline,
    );
    link.send(GenerationInput::Context(Box::new(dim.ctx.clone())));
    let wanted: Vec<ColumnPos> = region_columns(1)
        .into_iter()
        .map(|col| ColumnPos::new(col.x + dim.centre.x, col.z + dim.centre.z))
        .collect();
    for col in &wanted {
        want(&mut link, *col);
    }
    block_on(link.answered());

    let stored: Vec<_> = link.outputs().filter_map(stored).collect();
    assert_eq!(stored.len(), wanted.len(), "a wanted column was not stored");
    assert!(
        stored
            .iter()
            .any(|column| column.block_entities.iter().any(|entity| matches!(
                entity,
                GeneratedBlockEntity::MobSpawner { spawn_data: Some(data), .. }
                    if data.entity.get_string("id") == Some("minecraft:cave_spider")
            ))),
        "the mineshaft's spawner did not reach any stored column"
    );
}

fn generated_monument_column() -> (Dimension, GenerationAnswer) {
    let dim = fill_context(MONUMENT);
    let mut link = Link::new(
        GenerationStage::new(
            SchedulerConfig::default(),
            dim.ctx.terrain.layout.section_ys(),
        ),
        Placement::Inline,
    );
    link.send(GenerationInput::Context(Box::new(dim.ctx.clone())));
    want(&mut link, dim.centre);
    block_on(link.answered());
    let answer = link.outputs().next().expect("the column was answered");
    (dim, answer)
}

#[test]
fn a_column_asked_again_after_the_planner_dropped_its_start_tiles_keeps_its_structures() {
    let dim = fill_context(MONUMENT);
    let mut stage = GenerationStage::new(
        SchedulerConfig::default(),
        dim.ctx.terrain.layout.section_ys(),
    );
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(dim.ctx.clone())));
    let column = dim.centre;
    let mut structures = Vec::new();
    for _ in 0..2 {
        stage.receive(view_want(column));
        let mut answered = None;
        for _ in 0..10_000 {
            answered = end.step(&mut stage).find(|answer| answer.column == column);
            if answered.is_some() || !end.wait(&mut stage) {
                break;
            }
        }
        let answer = answered.expect("the column was answered");
        structures.push(stored(answer).expect("the column was stored").structures);
        let ctx = stage.ctx.clone().expect("the context arrived");
        let inputs = ctx.terrain.plan_inputs(&ctx.structures);
        stage.planner.retain(&inputs, [], 0);
    }
    assert!(
        !structures[0].references.is_empty(),
        "the first delivery carries the monument references"
    );
    assert_eq!(
        structures[1].references, structures[0].references,
        "the second delivery lost the structure references"
    );
}

#[test]
fn a_generated_monument_start_and_references_are_saved_with_the_column() {
    let (dim, answer) = generated_monument_column();
    let start_column = answer.column;
    let structures = stored(answer).expect("the column was stored").structures;
    let id = ResourceLocationBuf::minecraft("monument").unwrap();
    assert_eq!(
        structures.starts.get(&id).map(|start| start.references),
        Some(0)
    );
    assert_eq!(
        structures.references.get(&id),
        Some(&BTreeSet::from([start_column]))
    );

    let neighbour = ColumnPos::new(start_column.x + 1, start_column.z);
    let mut link = Link::new(
        GenerationStage::new(
            SchedulerConfig::default(),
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
    assert_eq!(
        touched.references.get(&id),
        Some(&BTreeSet::from([start_column]))
    );
}

#[test]
fn each_noise_dimension_plans_with_the_biomes_of_its_own_generator() {
    use crate::DimensionPlans;
    use crate::plan_dimensions::build_dimension_plans;
    use bevy_app::{App, Update};
    use mcrs_minecraft_biome::quart_pos::QuartPos;
    use mcrs_minecraft_block::definition::Blocks;
    use mcrs_minecraft_engine_columns::HeightmapPredicatesPlugin;
    use mcrs_minecraft_engine_dimension::DimensionList;
    use mcrs_minecraft_engine_dimensions::DimensionGenerators;
    use mcrs_minecraft_random::WorldSeed;
    use mcrs_minecraft_registries::CurrentRegistries;
    use mcrs_minecraft_registry_fixtures::{blocks, test_registries};
    use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
    use mcrs_minecraft_world_preset::dimension::bake;
    use mcrs_minecraft_world_preset::world_preset::WorldPreset;
    use mcrs_minecraft_worldgen_generator::template_names::named_templates;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::column_biomes;
    use mcrs_minecraft_worldgen_generator_fixtures::structures::template_file;
    use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;
    use mcrs_minecraft_worldgen_staging::WorldgenTemplates;

    let registries = test_registries();
    let presets = registries.registry::<WorldPreset>().unwrap();
    let normal = presets
        .get(
            presets
                .by_name(&ResourceLocationBuf::read("minecraft:normal").unwrap())
                .unwrap(),
        )
        .unwrap();
    let list = bake(&normal.dimensions, registries).unwrap();

    let mut app = App::new();
    app.insert_resource(CurrentRegistries::new(registries.clone()))
        .insert_resource(Blocks(Arc::clone(&blocks().0)))
        .insert_resource(WorldSeed(7))
        .insert_resource(WorldgenTemplates(
            named_templates(registries)
                .unwrap()
                .into_iter()
                .filter_map(|id| Some((id.clone(), template_file(&id)?.into_owned())))
                .collect(),
        ))
        .insert_resource(DimensionList::new(
            list.iter()
                .map(|(key, entry)| (key.clone(), entry.dimension_type)),
        ))
        .insert_resource(DimensionGenerators(
            list.iter()
                .map(|(_, entry)| entry.generator.clone())
                .collect(),
        ))
        .add_plugins(HeightmapPredicatesPlugin)
        .add_systems(Update, build_dimension_plans);
    app.update();

    let plans = &app.world().resource::<DimensionPlans>().0;
    let mut buffers = BiomeBuffers::default();
    let mut checked = 0;
    for (key, entry) in &list {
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
    let walk: Vec<(i32, usize)> = (0..12)
        .chain((1..12).rev())
        .map(|x| (x, 10))
        .chain([(0, settled)])
        .collect();
    let jump: Vec<(i32, usize)> = [(0, 10), (1, 10), (2, 10), (3, 10), (64, settled)]
        .into_iter()
        .chain([(3, 10), (2, 10)].into_iter().cycle().take(40))
        .chain([(1, 10), (0, settled)])
        .collect();
    let serial = SchedulerConfig {
        max_in_flight: 1,
        max_dispatch_per_pass: 1,
        num_threads: NonZeroUsize::new(1).unwrap(),
    };
    for (consumer, path) in [(Consumer::ModernOre, walk), (MINESHAFT, jump)] {
        leave_and_return(consumer, &path, serial.clone());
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

fn leave_and_return(consumer: Consumer, path: &[(i32, usize)], config: SchedulerConfig) {
    let dim = fill_context(consumer);
    let ctx = &dim.ctx;
    assert!(
        ctx.decoration.rung_count() > 0,
        "the neighbours of a column feed it"
    );
    let layout = ctx.terrain.layout;
    let rungs = ctx.decoration.rung_count();
    let mut stage = GenerationStage::new(config, layout.section_ys());
    let mut end = InlineEnd::new();
    stage.receive(GenerationInput::Context(Box::new(ctx.clone())));
    let distance = 2;
    let origin = dim.centre;
    let view = |x: i32| ChunkTrackingView {
        center: mcrs_voxel::SectionPos::new(origin.x + x, 0, origin.z),
        distance: distance as u8,
        vert_distance: 8,
        min_section_y: i32::MIN,
        max_section_y: i32::MAX,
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
    let mut asked = BTreeSet::new();
    for (at, &(x, iterations)) in path.iter().enumerate() {
        stage.receive(GenerationInput::Views(vec![view(x)]));
        for col in in_view(x) {
            if !generated.contains_key(&col) {
                asked.insert(col);
                stage.receive(view_want(col));
            }
        }
        for iteration in 0..iterations {
            if iteration % 16 == 0 {
                stage.release_plans();
            }
            for answer in end.step(&mut stage) {
                let column = answer.column;
                match answer.outcome {
                    GenerationOutcome::Failed => failed.push((at, column)),
                    GenerationOutcome::Missing => {}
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
                        let rows = (stored.min_section_y..)
                            .zip(stored.sections)
                            .map(|(y, section)| (y, section.blocks));
                        generated.entry(column).or_default().extend(rows);
                    }
                }
            }
            if !end.wait(&mut stage) && !stage.has_work() {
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
