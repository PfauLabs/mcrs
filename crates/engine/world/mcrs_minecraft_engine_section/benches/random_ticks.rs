use mcrs_minecraft_collision_query::NoBodies;
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};

use criterion::{Criterion, criterion_group, criterion_main};
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, BlockFacts, StepBlocks, StepSchedule, StepUpdates, StepWrites,
};
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_engine_section::{RandomListing, RandomTickIndex, SectionStates};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random_tick::{
    Footprints, GameTick, RandomPicks, RandomTickTable, RandomTicks, Serial, ShardId, StreamSeed,
};
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation::{
    BlockShard, Env, KernelConfig, SectionProperties, SimulatedSections, StepOutput, StepState,
    TileRun, TileScratch, random_step,
};
use mcrs_minecraft_simulation_queue::{SemanticOrder, TickQueue};
use mcrs_minecraft_volume::{
    Access, BlockVolume, BlockVolumeMut, Denied, SectionBlocksMut, Unavailable, Volume,
};
use mcrs_minecraft_volume_paletted::{PalettedSection, PalettedSectionMut};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, LocalPos, SectionPos};

const TICKING_PER_SECTION: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bench;

impl Kinds for Bench {
    type Block = u16;
    type Fluid = u16;
}

struct Facts;

impl BlockFacts<Bench> for Facts {
    fn block_of(&self, state: BlockStateId) -> u16 {
        state.index() as u16
    }

    fn fluid_of(&self, _: BlockStateId) -> Option<u16> {
        None
    }

    fn void_air(&self) -> BlockStateId {
        BlockStateId::AIR
    }

    fn is_air(&self, state: BlockStateId) -> bool {
        state == BlockStateId::AIR
    }

    fn is_rail(&self, _: BlockStateId) -> bool {
        false
    }

    fn is_redstone_wire(&self, _: BlockStateId) -> bool {
        false
    }

    fn wire_connects(&self, _: BlockStateId, _: mcrs_minecraft_core::Direction) -> bool {
        false
    }

    fn is_comparator(&self, _: BlockStateId) -> bool {
        false
    }

    fn is_redstone_conductor(&self, _: BlockStateId) -> bool {
        false
    }

    fn has_analog_output(&self, _: BlockStateId) -> bool {
        false
    }

    fn legacy_block_of_fluid(&self, state: BlockStateId) -> BlockStateId {
        state
    }
}

#[derive(Default)]
struct Counted {
    runs: AtomicU64,
}

impl BlockBehaviour<Bench> for Counted {
    fn random_tick<W: StepBlocks + StepWrites + StepSchedule<Bench> + StepUpdates<Bench>>(
        &self,
        cx: &mut W,
        at: BlockPos,
        _: BlockStateId,
        _: &mut LegacyRandom,
    ) {
        self.runs.fetch_add(1, Ordering::Relaxed);
        for dx in -1..=1 {
            for dy in -3..=2 {
                for dz in -1..=1 {
                    black_box(
                        cx.state(BlockPos::new(at.x + dx, at.y + dy, at.z + dz))
                            .ok(),
                    );
                }
            }
        }
    }
}

struct World {
    template: ChunkBlocks,
    index: RandomTickIndex,
}

impl Volume for World {
    fn bounds(&self) -> BoundingBox {
        BoundingBox {
            min: BlockPos::new(i32::MIN, -64, i32::MIN),
            max: BlockPos::new(i32::MAX, 319, i32::MAX),
        }
    }

    fn access(&self, _: SectionPos) -> Access {
        Access::Write
    }
}

impl BlockVolume for World {
    type Section<'a> = PalettedSection<'a>;

    fn section(&self, _: SectionPos) -> Result<PalettedSection<'_>, Unavailable> {
        Ok(PalettedSection(&self.template.0.0))
    }
}

impl BlockVolumeMut for World {
    type SectionMut<'a> = PalettedSectionMut<'a>;

    fn section_mut(&mut self, _: SectionPos) -> Result<PalettedSectionMut<'_>, Denied> {
        Err(Denied::ReadOnly)
    }
}

impl SimulatedSections for World {
    fn properties(&self, _: SectionPos) -> SectionProperties {
        SectionProperties::all()
    }
}

fn world(stone: BlockStateId, grass: BlockStateId, table: &RandomTickTable) -> World {
    let mut template = ChunkBlocks::new(SectionStates::homogeneous(stone));
    let mut blocks = PalettedSectionMut(&mut template.make_mut().0);
    for slot in 0..TICKING_PER_SECTION {
        blocks.set(
            LocalPos::from_index(slot * 4096 / TICKING_PER_SECTION),
            grass,
        );
    }
    let mut index = RandomTickIndex::new(table.clone());
    for x in 0..128 {
        for z in 0..128 {
            for y in -4..12 {
                let section = PalettedSection(&template.0.0);
                index.insert(SectionPos::new(x, y, z), &section, true);
            }
        }
    }
    World { template, index }
}

fn random_ticks(c: &mut Criterion) {
    let (Some(stone), Some(grass)) = (BlockStateId::checked(1, 3), BlockStateId::checked(2, 3))
    else {
        return;
    };
    let table = RandomTickTable::new([grass], |_| RandomTicks::BLOCK);
    let mut world = world(stone, grass, &table);
    let behaviour = Counted::default();
    let config = KernelConfig::default();
    let env = Env {
        partition: ShardId(0),
        facts: &Facts,
        behaviour: &behaviour,
        policy: &SemanticOrder,
        config: &config,
        bodies: &NoBodies,
    };
    let seed = StreamSeed::new(4, "minecraft:overworld");
    let footprints = Footprints::default();
    let mut listing = RandomListing::default();
    let mut shard = BlockShard::new();
    let mut block_ticks = TickQueue::new();
    let mut fluid_ticks = TickQueue::new();
    let mut tiles = TileScratch::new();
    let mut out = StepOutput::default();
    let mut now = 0;

    c.bench_function("draw the picks", |b| {
        b.iter(|| {
            world.index.draw(
                |_| true,
                3,
                seed.sections(GameTick(0)),
                black_box(&mut listing),
                &Serial,
            );
        });
    });
    c.bench_function("random step", |b| {
        b.iter(|| {
            now += 1;
            world.index.draw(
                |_| true,
                3,
                seed.sections(GameTick(now)),
                &mut listing,
                &Serial,
            );
            let picks = RandomPicks {
                columns: &[],
                hits: &listing.hits,
                speed: 3,
                table: &table,
                footprints: &footprints,
                seed,
            };
            random_step(
                StepState {
                    shard: &mut shard,
                    block_ticks: &mut block_ticks,
                    fluid_ticks: &mut fluid_ticks,
                },
                GameTick(now),
                &mut world,
                &env,
                picks,
                &mut out,
                TileRun {
                    scratch: &mut tiles,
                    spread: &Serial,
                },
            );
        });
    });
    let runs = behaviour.runs.load(Ordering::Relaxed) as f64;
    println!(
        "{:.0} handler runs in each step; {} picks ran again",
        runs / now as f64,
        out.report.random_reruns,
    );
}

criterion_group!(benches, random_ticks);
criterion_main!(benches);
