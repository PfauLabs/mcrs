#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "a bench reports a failure by panicking"
)]

use std::cell::RefCell;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bevy_ecs::prelude::{Entity, World};
use bevy_ecs::system::SystemState;
use bevy_tasks::{TaskPool, TaskPoolBuilder};
use criterion::{Criterion, criterion_group, criterion_main};
use mcrs_minecraft_anvil::{Chunk, PaletteLookup, Properties, parse_chunk_in_slot};
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry};
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, BlockFacts, FactFlags, StateFacts, StepBlocks, StepSchedule, StepUpdates,
    StepWrites,
};
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_chunk::section_states;
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block::PoolSpread;
use mcrs_minecraft_engine_column_lifecycle::SectionSimulation;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_section::{
    DimensionViewMut, RandomListing, RandomTickIndex, SectionBundle, SectionIndex, Ticking,
    WorldViewMut,
};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random_tick::{
    Footprints, GameTick, RandomPicks, RandomTickTable, RandomTicks, ShardId, Spread, StreamSeed,
    TickingSectionMut,
};
use mcrs_minecraft_region_disk::CorpusBlockStates;
use mcrs_minecraft_region_file::{RegionError, RegionFile};
use mcrs_minecraft_registry_fixtures::test_corpus;
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation::{
    BlockShard, Env, KernelConfig, SectionProperties, SimulatedSections, StepOutput, StepState,
    TileRun, TileScratch,
};
use mcrs_minecraft_simulation_queue::{SemanticOrder, TickQueue};
use mcrs_minecraft_volume::{
    Access, BlockVolume, BlockVolumeMut, ColumnLayout, Denied, Unavailable, Volume,
};
use mcrs_minecraft_volume_paletted::{PalettedSection, PalettedSectionMut};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, ColumnPos, SectionPos};

const SPEED: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bench;

impl Kinds for Bench {
    type Block = u16;
    type Fluid = u16;
}

#[derive(Clone, Copy)]
struct Footprint {
    dx: i32,
    low: i32,
    high: i32,
    run_below: bool,
    calls: u8,
}

const fn bounded(dx: i32, low: i32, high: i32) -> Footprint {
    Footprint {
        dx,
        low,
        high,
        run_below: false,
        calls: 1,
    }
}

const fn run(dx: i32, high: i32) -> Footprint {
    Footprint {
        run_below: true,
        ..bounded(dx, 0, high)
    }
}

fn flag(block: &BlockEntry, state: BlockStateId, property: &str) -> Option<bool> {
    block
        .value_of(state, property)
        .map(|value| value.renders_to("true"))
}

fn ages(definitions: &BlockDefinitions, name: &str) -> bool {
    if name.starts_with("waxed_") || name.starts_with("oxidized_") {
        return false;
    }
    let base = name
        .strip_prefix("exposed_")
        .or_else(|| name.strip_prefix("weathered_"))
        .unwrap_or(name);
    let base = if base == "copper_block" {
        "copper"
    } else {
        base
    };
    definitions
        .block(&format!("minecraft:oxidized_{base}"))
        .is_some()
}

fn footprint(
    definitions: &BlockDefinitions,
    block: &BlockEntry,
    state: BlockStateId,
) -> Option<Footprint> {
    let name = block.identifier.path();
    Some(match name {
        "grass_block" | "mycelium" => bounded(1, -3, 2),
        "crimson_nylium" | "warped_nylium" => bounded(0, 0, 1),
        "wheat" | "carrots" | "potatoes" | "beetroots" | "torchflower_crop" | "pumpkin_stem"
        | "melon_stem" => bounded(1, -1, 0),
        "pitcher_crop" => bounded(1, -1, 1),
        "mangrove_propagule" if flag(block, state, "hanging") == Some(true) => bounded(0, 0, 1),
        "mangrove_propagule" => bounded(10, -13, 34),
        "bamboo_sapling" => bounded(0, 0, 1),
        _ if name.ends_with("_sapling") => bounded(10, -13, 34),
        "cocoa" | "nether_wart" | "sweet_berry_bush" => bounded(0, 0, 1),
        "brown_mushroom" | "red_mushroom" => bounded(5, -6, 5),
        _ if name.ends_with("_leaves") => {
            if flag(block, state, "persistent") != Some(false) {
                return None;
            }
            bounded(0, 0, 0)
        }
        "ice" | "snow" => bounded(0, 0, 0),
        "farmland" => bounded(4, 0, 1),
        "sugar_cane" | "nether_portal" => run(0, 1),
        "cactus" => run(1, 1),
        "bamboo" => bounded(0, -16, 1),
        "vine" => bounded(4, -1, 1),
        "kelp" | "twisting_vines" => bounded(0, 0, 1),
        "weeping_vines" | "cave_vines" | "turtle_egg" => bounded(0, -1, 0),
        "chorus_flower" => bounded(2, -5, 2),
        "pointed_dripstone" => bounded(0, -22, 12),
        "icicle" => bounded(0, -15, 2),
        "sulfur_spike" => bounded(0, -13, 2),
        "budding_amethyst" => bounded(1, -1, 1),
        "redstone_ore" | "deepslate_redstone_ore" => {
            if flag(block, state, "lit") != Some(true) {
                return None;
            }
            bounded(0, 0, 0)
        }
        "open_eyeblossom" | "closed_eyeblossom" => bounded(3, -2, 2),
        "potted_open_eyeblossom" | "potted_closed_eyeblossom" | "dried_ghast" | "firefly_bush" => {
            bounded(0, 0, 0)
        }
        "lava" => Footprint {
            calls: 2,
            ..bounded(3, 0, 3)
        },
        _ if ages(definitions, name) => bounded(4, -4, 4),
        _ => return None,
    })
}

fn facts(states: impl Iterator<Item = BlockStateId>) -> Option<BlockFacts<Bench>> {
    let rows = states.map(|state| StateFacts {
        flags: if state == BlockStateId::AIR {
            FactFlags::AIR
        } else {
            FactFlags::empty()
        },
        block_of_fluid: state,
        ..StateFacts::plain(state.number())
    });
    BlockFacts::from_rows(rows.collect(), Vec::new(), BlockStateId::AIR, 0)
}

#[derive(Clone, Copy, Debug)]
enum Handler {
    OneRead,
    FullBox,
}

struct Reads<'r> {
    rows: &'r [Option<Footprint>],
    handler: Handler,
    runs: AtomicU64,
}

impl BlockBehaviour<Bench> for Reads<'_> {
    fn random_ticks(&self, state: BlockStateId) -> RandomTicks {
        match self.rows.get(state.index()) {
            Some(Some(_)) => RandomTicks::BLOCK,
            _ => RandomTicks::empty(),
        }
    }

    fn reach(&self, state: BlockStateId) -> u8 {
        reach(self.rows, state)
    }

    fn random_tick<W: StepBlocks + StepWrites + StepSchedule<Bench> + StepUpdates<Bench>>(
        &self,
        cx: &mut W,
        at: BlockPos,
        state: BlockStateId,
        _: &mut LegacyRandom,
    ) {
        let Some(Some(row)) = self.rows.get(state.index()).copied() else {
            return;
        };
        self.runs.fetch_add(1, Ordering::Relaxed);
        if let Handler::OneRead = self.handler {
            black_box(cx.state(BlockPos::new(at.x, at.y + 1, at.z)).ok());
            return;
        }
        for _ in 0..row.calls {
            for dx in -row.dx..=row.dx {
                for dy in row.low..=row.high {
                    for dz in -row.dx..=row.dx {
                        black_box(
                            cx.state(BlockPos::new(at.x + dx, at.y + dy, at.z + dz))
                                .ok(),
                        );
                    }
                }
            }
            let mut y = at.y - 1;
            while row.run_below && cx.state(BlockPos::new(at.x, y, at.z)) == Ok(state) {
                y -= 1;
            }
        }
    }
}

struct AnyBiome;

impl PaletteLookup<u8> for AnyBiome {
    fn resolve(&mut self, _: &str, _: Properties<'_>) -> Option<u8> {
        Some(0)
    }
}

struct Area {
    dimension: String,
    centre: ColumnPos,
    radius: i32,
}

impl Area {
    fn from_env() -> Self {
        #[expect(
            clippy::disallowed_methods,
            reason = "a bench takes the area of its input from the environment"
        )]
        let Ok(text) = std::env::var("MCRS_BENCH_AREA") else {
            return Self {
                dimension: "overworld".to_owned(),
                centre: ColumnPos::new(0, 0),
                radius: i32::MAX,
            };
        };
        let mut words = text.split_whitespace();
        let mut word = || {
            words
                .next()
                .expect("MCRS_BENCH_AREA is `<dimension> <x> <z> <radius>`")
        };
        let dimension = word().to_owned();
        let mut number = || {
            word()
                .parse::<i32>()
                .expect("MCRS_BENCH_AREA holds integers")
        };
        Self {
            dimension,
            centre: ColumnPos::new(number() >> 4, number() >> 4),
            radius: number(),
        }
    }

    fn contains(&self, pos: ColumnPos) -> bool {
        pos.chebyshev_distance(self.centre) <= self.radius
    }
}

fn region_dir(world: &Path, dimension: &str) -> PathBuf {
    let current = world.join(format!("dimensions/minecraft/{dimension}/region"));
    if current.is_dir() {
        current
    } else {
        world.join("region")
    }
}

fn blocks_complete(chunk: &Chunk) -> bool {
    chunk.status == ChunkStatus::Full
        || chunk.retrogen.as_ref().is_some_and(|retrogen| {
            retrogen.target_status == ChunkStatus::Full
                && !retrogen.has_below_zero_retrogen
                && retrogen
                    .statuses_to_rerun
                    .iter()
                    .all(|status| matches!(status, ChunkStatus::Biomes | ChunkStatus::NoiseBiomes))
        })
}

struct Loaded {
    world: World,
    dimension: Entity,
}

fn load(
    world: &Path,
    area: &Area,
    definitions: &BlockDefinitions,
    table: &Baked<RandomTickTable>,
) -> Loaded {
    let state_count = definitions.state_count();
    let mut ecs = World::new();
    let dimension = ecs.spawn_empty().id();
    let mut section_index = SectionIndex::new();
    let mut index = RandomTickIndex::new(table.clone());
    let mut sections = 0;
    let (mut columns, mut failed) = (0, 0);
    let mut first_error = None;
    let dir = region_dir(world, &area.dimension);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("the world holds a region directory of the dimension")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "mca"))
        .collect();
    files.sort();
    for path in files {
        let Ok(region) = RegionFile::open(&path) else {
            continue;
        };
        for pos in region.header().present().collect::<Vec<_>>() {
            if !area.contains(pos) {
                continue;
            }
            let read = region
                .stored_record(pos)
                .map_err(|error| RegionError {
                    path: error.path,
                    kind: error.kind.widen(),
                })
                .and_then(|stored| {
                    stored.map_or(Ok(None), |stored| {
                        stored.decode(|nbt| {
                            let mut blocks = CorpusBlockStates(definitions);
                            parse_chunk_in_slot(pos, nbt, &mut blocks, &mut AnyBiome, |_| true)
                        })
                    })
                });
            match read {
                Ok(Some(read)) if blocks_complete(&read.value) => {
                    columns += 1;
                    for section in read.value.sections {
                        let Some(blocks) = section.block_states else {
                            continue;
                        };
                        let states = section_states(&blocks, state_count);
                        let at = SectionPos::new(pos.x, i32::from(section.y), pos.z);
                        let blocks = ChunkBlocks::new(states);
                        let entity = ecs
                            .spawn(SectionBundle::new(InDimension(dimension), at))
                            .id();
                        section_index.insert(at, entity);
                        section_index.land(
                            at,
                            entity,
                            blocks,
                            Some(&mut index),
                            Ticking::RandomTicked,
                        );
                        sections += 1;
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    failed += 1;
                    first_error.get_or_insert_with(|| error.to_string());
                }
            }
        }
    }
    println!(
        "{}: {columns} columns with complete blocks, {} sections, {failed} columns failed{}",
        world.display(),
        sections,
        first_error.map_or(String::new(), |error| format!(" (first: {error})")),
    );
    let simulation: SectionSimulation = section_index.with_blocks().map(|(pos, ..)| pos).collect();
    ecs.entity_mut(dimension).insert((
        section_index,
        simulation,
        DimensionTypeConfig::new(-64, 384),
    ));
    ecs.insert_resource(index);
    Loaded {
        world: ecs,
        dimension,
    }
}

struct SavedVolume<'a>(DimensionViewMut<'a>);

impl Volume for SavedVolume<'_> {
    fn bounds(&self) -> BoundingBox {
        self.0.bounds()
    }

    fn access(&self, section: SectionPos) -> Access {
        self.0.access(section)
    }

    fn column_layout(&self) -> Option<ColumnLayout> {
        self.0.column_layout()
    }
}

impl SimulatedSections for SavedVolume<'_> {
    fn properties(&self, section: SectionPos) -> SectionProperties {
        match self.access(section) {
            Access::Write => SectionProperties::all(),
            _ => SectionProperties::empty(),
        }
    }
}

impl BlockVolume for SavedVolume<'_> {
    type Section<'b>
        = PalettedSection<'b>
    where
        Self: 'b;

    fn section(&self, at: SectionPos) -> Result<PalettedSection<'_>, Unavailable> {
        self.0.section(at)
    }
}

impl BlockVolumeMut for SavedVolume<'_> {
    type SectionMut<'b>
        = TickingSectionMut<'b, PalettedSectionMut<'b>>
    where
        Self: 'b;

    fn section_mut(&mut self, at: SectionPos) -> Result<Self::SectionMut<'_>, Denied> {
        self.0.section_mut(at)
    }
}

const STEPS: u32 = 50;

struct Call {
    wall: Duration,
    busy: Duration,
}

struct Timed<'p> {
    pool: &'p TaskPool,
    calls: Option<RefCell<Vec<Call>>>,
}

impl Spread for Timed<'_> {
    fn spread<T: Send, R: Fn(&mut T) + Sync>(&self, items: &mut [T], run: &R) {
        let spread = PoolSpread(Some(self.pool));
        let Some(calls) = &self.calls else {
            return spread.spread(items, run);
        };
        let busy = AtomicU64::new(0);
        let start = Instant::now();
        spread.spread(items, &|item: &mut T| {
            let start = Instant::now();
            run(item);
            busy.fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        });
        calls.borrow_mut().push(Call {
            wall: start.elapsed(),
            busy: Duration::from_nanos(busy.into_inner()),
        });
    }
}

fn print_calls(threads: usize, step: Duration, calls: &[Call]) {
    let per_step = calls.len() / STEPS as usize;
    let mut text = format!("{threads} threads: step {:.3} ms", ms(step / STEPS));
    let mut spread = Duration::ZERO;
    let mut idle = Duration::ZERO;
    for slot in 0..per_step {
        let (wall, busy) = calls
            .iter()
            .skip(slot)
            .step_by(per_step)
            .fold((Duration::ZERO, Duration::ZERO), |(wall, busy), call| {
                (wall + call.wall, busy + call.busy)
            });
        let slot_idle = wall.saturating_sub(busy / threads as u32);
        spread += wall;
        idle += slot_idle;
        let name = if slot == 0 { "walk" } else { "phase" };
        text += &format!(
            ", {name} {:.3} (idle {:.3})",
            ms(wall / STEPS),
            ms(slot_idle / STEPS)
        );
    }
    println!(
        "{text}, serial rest {:.3}, idle in all {:.3} ms",
        ms(step.saturating_sub(spread) / STEPS),
        ms(idle / STEPS)
    );
}

fn on_threads(c: &mut Criterion, handler: Handler, mut step: impl FnMut(&Timed)) {
    for threads in [1, 4, 8, 16] {
        let pool = TaskPoolBuilder::new().num_threads(threads).build();
        let plain = Timed {
            pool: &pool,
            calls: None,
        };
        c.bench_function(
            &format!("random step on a save, {handler:?}, {threads} threads"),
            |b| b.iter(|| step(&plain)),
        );
        let timed = Timed {
            pool: &pool,
            calls: Some(RefCell::default()),
        };
        let start = Instant::now();
        for _ in 0..STEPS {
            step(&timed);
        }
        let calls = timed.calls.map(RefCell::into_inner).unwrap_or_default();
        print_calls(threads, start.elapsed(), &calls);
    }
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

fn reach(rows: &[Option<Footprint>], state: BlockStateId) -> u8 {
    rows.get(state.index())
        .copied()
        .flatten()
        .map_or(Footprints::DEFAULT, |row| row.dx as u8)
}

fn rows(definitions: &BlockDefinitions) -> Vec<Option<Footprint>> {
    let mut rows = vec![None; definitions.state_count()];
    for block in definitions.blocks() {
        let base = usize::from(block.base_state_id.number());
        for offset in 0..usize::from(block.state_count) {
            let state = BlockStateId::checked((base + offset) as u16, definitions.state_count())
                .expect("a state of the block");
            rows[state.index()] = footprint(definitions, block, state);
        }
    }
    rows
}

fn picks<'a>(
    listing: &'a RandomListing,
    table: &'a RandomTickTable,
    footprints: &'a Footprints,
    seed: StreamSeed,
) -> RandomPicks<'a> {
    RandomPicks {
        columns: &listing.columns,
        hits: &listing.hits,
        speed: SPEED,
        table,
        footprints,
        seed,
    }
}

fn bench_world() -> Option<std::ffi::OsString> {
    #[expect(
        clippy::disallowed_methods,
        reason = "a bench takes the path of its input from the environment"
    )]
    let world = std::env::var_os("MCRS_BENCH_WORLD");
    world
}

fn random_ticks_on_a_save(c: &mut Criterion) {
    let Some(world) = bench_world() else {
        println!(
            "skipped: MCRS_BENCH_WORLD names no world directory (a save upgraded to the current save format)"
        );
        return;
    };
    let area = Area::from_env();
    let definitions = &test_corpus().0.0;
    let rows = rows(definitions);
    let states = || definitions.states();
    let table = Baked::new(RandomTickTable::new(states(), |state| {
        match rows[state.index()] {
            Some(_) => RandomTicks::BLOCK,
            None => RandomTicks::empty(),
        }
    }));
    let Loaded {
        world: mut ecs,
        dimension,
    } = load(Path::new(&world), &area, definitions, &table);
    let mut state: SystemState<WorldViewMut> = SystemState::new(&mut ecs);
    let mut blocks = state.get_mut(&mut ecs).expect("valid params");
    let mut volume = SavedVolume(blocks.get_mut(dimension).expect("a dimension"));
    let config = KernelConfig::default();
    let facts = facts(states()).expect("the states fit the table");
    let seed = StreamSeed::new(4, &format!("minecraft:{}", area.dimension));
    let footprints = Footprints::new(states(), |state| reach(&rows, state));
    let mut listing = RandomListing::default();
    let mut shard = BlockShard::new();
    let mut block_ticks = TickQueue::new();
    let mut fluid_ticks = TickQueue::new();
    let mut scratch = TileScratch::default();
    let mut out = StepOutput::default();
    let mut now = 0;
    for handler in [Handler::OneRead, Handler::FullBox] {
        let behaviour = Reads {
            rows: &rows,
            handler,
            runs: AtomicU64::new(0),
        };
        let env = Env {
            partition: ShardId(0),
            facts: &facts,
            behaviour: &behaviour,
            policy: &SemanticOrder,
            config: &config,
        };
        let steps = now;
        let step = |spread: &Timed| {
            now += 1;
            out.clear();
            volume
                .0
                .random_ticks_mut()
                .expect("the world holds a random tick index")
                .draw(
                    |_| true,
                    SPEED,
                    seed.sections(GameTick(now)),
                    &mut listing,
                    spread,
                );
            let picks = picks(&listing, &table, &footprints, seed);
            let tiles = TileRun {
                scratch: &mut scratch,
                spread,
            };
            env.random_step(
                StepState {
                    shard: &mut shard,
                    block_ticks: &mut block_ticks,
                    fluid_ticks: &mut fluid_ticks,
                },
                GameTick(now),
                &mut volume,
                picks,
                &mut out,
                tiles,
            );
            assert_eq!(
                out.report.random_reruns, 0,
                "a read-only handler of Table 1 fits"
            );
        };
        on_threads(c, handler, step);
        let runs = behaviour.runs.load(Ordering::Relaxed) as f64;
        println!(
            "{handler:?}: {:.0} handler runs in each step, {} precipitation columns",
            runs / (now - steps).max(1) as f64,
            listing.columns.len(),
        );
    }
}

criterion_group!(benches, random_ticks_on_a_save);
criterion_main!(benches);
