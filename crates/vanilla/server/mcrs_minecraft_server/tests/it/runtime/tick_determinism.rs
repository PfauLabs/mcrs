use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::support::write_block;
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_chunk::{BlockLight, LightStorage, SkyLight};
use mcrs_minecraft_engine_cells::DimensionExecutor;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_edge::TileDeltaLog;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_section::{BlockEntity, ColumnPosComponent, SectionIndex, SectionStage};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_heightmap::{MotionHeightmap, SurfaceHeightmap};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use crate::host_app::label_of;
use crate::world::world_server::{
    OVERWORLD, WorldServer, block_state, cell_worlds, lockstep_tick, spawn_viewer,
    wait_for_generation,
};

const SHORT_TICKS: usize = 46;

struct Scenario {
    player: Entity,
    glowstone: BlockStateId,
    stone: BlockStateId,
}

impl Scenario {
    fn script(&self, world: &mut World, at: usize) {
        match at {
            30 => {
                for x in 0..4 {
                    write_block(
                        world,
                        BlockPos::new(x * 5, 90, 3),
                        self.glowstone,
                        BlockUpdateFlags::all(),
                    );
                }
                write_block(
                    world,
                    BlockPos::new(8, 95, 8),
                    self.stone,
                    BlockUpdateFlags::all(),
                );
            }
            34 => {
                let mut transform = world
                    .get_mut::<Transform>(self.player)
                    .expect("the player stands somewhere");
                transform.translation.x += 48.0;
            }
            45 => {
                write_block(
                    world,
                    BlockPos::new(5, 90, 3),
                    BlockStateId::AIR,
                    BlockUpdateFlags::all(),
                );
                for z in 0..3 {
                    write_block(
                        world,
                        BlockPos::new(56, 92, z * 7),
                        self.glowstone,
                        BlockUpdateFlags::all(),
                    );
                }
            }
            _ => {}
        }
    }
}

struct HashWriter<'a>(&'a mut DefaultHasher);

impl fmt::Write for HashWriter<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.write(text.as_bytes());
        Ok(())
    }
}

fn hash_debug(hasher: &mut DefaultHasher, value: &impl fmt::Debug) {
    fmt::write(&mut HashWriter(hasher), format_args!("{value:?}")).expect("hashing never fails");
}

fn hash_light(hasher: &mut DefaultHasher, light: Option<&LightStorage>) {
    match light {
        None => 0u8.hash(hasher),
        Some(LightStorage::Empty) => (1u8, 0u8).hash(hasher),
        Some(LightStorage::Uniform(value)) => (1u8, *value).hash(hasher),
        Some(LightStorage::Dense(packed)) => {
            let bytes = &packed.0[..];
            let first = bytes[0];
            if first >> 4 == first & 0x0F && bytes.iter().all(|&byte| byte == first) {
                (1u8, first & 0x0F).hash(hasher);
            } else {
                2u8.hash(hasher);
                bytes.hash(hasher);
            }
        }
    }
}

fn world_hash(world: &mut World, hashed: Hashed) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut sections: Vec<_> = world
        .query::<(
            &SectionPos,
            &InDimension,
            &SectionStage,
            Option<&BlockLight>,
            Option<&SkyLight>,
        )>()
        .iter(world)
        .collect();
    sections.sort_by_key(|(pos, ..)| (pos.x, pos.y, pos.z));
    for (pos, &InDimension(dim), stage, block, sky) in sections {
        let chunk = world
            .get::<SectionIndex>(dim)
            .and_then(|index| index.blocks(*pos));
        pos.hash(&mut hasher);
        hash_debug(&mut hasher, stage);
        hash_light(&mut hasher, block.map(|light| &light.0));
        hash_light(&mut hasher, sky.map(|light| &light.0));
        if hashed == Hashed::WithBlocks {
            hash_debug(&mut hasher, &chunk.map(|chunk| &chunk.0));
        }
    }
    let mut columns: Vec<_> = world
        .query::<(
            &ColumnPosComponent,
            Option<&SurfaceHeightmap>,
            Option<&MotionHeightmap>,
        )>()
        .iter(world)
        .collect();
    columns.sort_by_key(|(pos, ..)| (pos.0.x, pos.0.z));
    for (pos, surface, motion) in columns {
        pos.0.hash(&mut hasher);
        hash_debug(&mut hasher, &surface);
        hash_debug(&mut hasher, &motion);
    }
    let mut block_entities: Vec<_> = world.query::<&BlockEntity>().iter(world).collect();
    block_entities.sort_by_key(|block_entity| {
        let pos = block_entity.0.position();
        pos.map(|pos| (pos.x, pos.y, pos.z))
    });
    for block_entity in block_entities {
        hash_debug(&mut hasher, block_entity);
    }
    let mut players: Vec<_> = world
        .query_filtered::<(&Owner, &Transform), With<Player>>()
        .iter(world)
        .collect();
    players.sort_by_key(|(owner, _)| owner.0.0);
    for (owner, transform) in players {
        owner.0.hash(&mut hasher);
        hash_debug(&mut hasher, transform);
    }
    hasher.finish()
}

fn run(worlds: WorldPlacement, executor: DimensionExecutor, ticks: usize) -> Vec<u64> {
    let mut app = WorldServer {
        worlds,
        executor,
        ..WorldServer::default()
    }
    .start();
    let label = label_of(&app, OVERWORLD);
    wait_for_generation(&mut app, label);
    let glowstone = block_state(&app, "minecraft:glowstone");
    let stone = block_state(&app, "minecraft:stone");
    let world = first_cell(&mut app, label);
    let scenario = Scenario {
        player: spawn_viewer(world, PlayerSession(1), DVec3::new(8.5, 100.0, 8.5), 2),
        glowstone,
        stone,
    };

    app.init_resource::<TileDeltaLog>();
    let mut published_tiles = 0;
    let mut hashes = Vec::with_capacity(ticks + 1);
    for at in 0..ticks {
        scenario.script(first_cell(&mut app, label), at);
        lockstep_tick(&mut app, label);
        let mut hasher = DefaultHasher::new();
        for world in cell_worlds(&mut app, label) {
            world_hash(world, Hashed::WithoutBlocks).hash(&mut hasher);
        }
        let logged = std::mem::take(&mut app.world_mut().resource_mut::<TileDeltaLog>().0);
        for entry in logged.iter().filter(|entry| entry.dimension == label) {
            hash_debug(&mut hasher, &entry.deltas);
            published_tiles += entry.deltas.tiles.len();
        }
        hashes.push(hasher.finish());
    }
    let mut hasher = DefaultHasher::new();
    let mut loaded = Vec::new();
    for world in cell_worlds(&mut app, label) {
        world_hash(world, Hashed::WithBlocks).hash(&mut hasher);
        loaded.push(
            world
                .query::<&SectionStage>()
                .iter(world)
                .filter(|stage| **stage == SectionStage::Loaded)
                .count(),
        );
    }
    hashes.push(hasher.finish());
    assert!(
        loaded.iter().all(|&loaded| loaded > 0),
        "a cell generated nothing, so it compares nothing: {loaded:?}"
    );
    assert!(
        published_tiles > 0,
        "the player published no tile delta, so the deltas compare nothing"
    );
    hashes
}

fn first_cell(app: &mut App, label: Entity) -> &mut World {
    cell_worlds(app, label)
        .into_iter()
        .next()
        .expect("the world has a cell")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hashed {
    WithBlocks,
    WithoutBlocks,
}

fn first_divergence(left: &[u64], right: &[u64]) -> Option<usize> {
    left.iter()
        .zip(right)
        .position(|(left, right)| left != right)
}

fn assert_runs_match_one_thread(others: &[(WorldPlacement, DimensionExecutor)], ticks: usize) {
    let reference = run(WorldPlacement::Inline, DimensionExecutor::Single, ticks);
    for &(worlds, executor) in others {
        assert_eq!(
            first_divergence(&reference, &run(worlds, executor, ticks)),
            None,
            "{worlds:?} with {executor:?} diverges from Inline with Single at the tick shown (the last entry holds the blocks)"
        );
    }
}

#[test]
fn the_world_a_tick_produces_does_not_depend_on_the_threads() {
    assert_runs_match_one_thread(
        &[
            (WorldPlacement::Thread, DimensionExecutor::Single),
            (WorldPlacement::Pool, DimensionExecutor::Single),
        ],
        SHORT_TICKS,
    );
}

#[test]
fn the_world_a_tick_produces_does_not_depend_on_the_executor() {
    assert_runs_match_one_thread(
        &[
            (WorldPlacement::Inline, DimensionExecutor::Multi),
            (WorldPlacement::Thread, DimensionExecutor::Multi),
            (WorldPlacement::Pool, DimensionExecutor::Multi),
        ],
        SHORT_TICKS,
    );
}
