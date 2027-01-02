use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use crate::support::write_block;
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_chunk::{BlockLight, LightStorage, SkyLight};
use mcrs_minecraft_dimension_job_fixtures::JobPoint;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_cells::DimensionExecutor;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_section::{BlockEntity, ColumnPosComponent, SectionIndex, SectionStage};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_heightmap::{MotionHeightmap, SurfaceHeightmap};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_vanilla_light::LightLink;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use crate::host_app::{self, Arrival, admit, label_of, replicated, send_job, sent_to, session_of};
use crate::world::column_store::{Client, sent_view};
use crate::world::world_server::{
    OVERWORLD, WorldServer, block_state, in_dimension, in_dimension_to, wait_for_generation,
};

const SHORT_TICKS: usize = 46;
const SCRIPTED_TICKS: [usize; 3] = [30, 34, 45];
const QUIET_TICKS: usize = 20;
const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Clone, Copy)]
struct Scenario {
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
                let mut players = world.query_filtered::<&mut Transform, With<Player>>();
                for mut transform in players.iter_mut(world) {
                    transform.translation.x += 48.0;
                }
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
            hash_debug(&mut hasher, &chunk);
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

struct Run {
    app: App,
    label: Entity,
    scenario: Scenario,
    sessions: [PlayerSession; 2],
    replicated_packets: usize,
}

impl Run {
    fn start(worlds: WorldPlacement, executor: DimensionExecutor) -> Self {
        let mut app = WorldServer {
            worlds,
            executor,
            ..WorldServer::default()
        }
        .start();
        let label = label_of(&app, OVERWORLD);
        wait_for_generation(&mut app, label);
        let scenario = Scenario {
            glowstone: block_state(&app, "minecraft:glowstone"),
            stone: block_state(&app, "minecraft:stone"),
        };
        let sessions = [(1, "first", 8.5), (2, "second", 10.5)].map(|(uuid, name, x)| {
            let arrival = Arrival {
                uuid: Uuid::from_u128(uuid),
                name,
                position: DVec3::new(x, 100.0, 8.5),
                view_distance: 2,
            };
            let anchor = admit(&mut app, label, &arrival);
            session_of(&app, anchor).expect("the player has a session")
        });
        Self {
            app,
            label,
            scenario,
            sessions,
            replicated_packets: 0,
        }
    }

    fn script(&self, at: usize) {
        let scenario = self.scenario;
        drop(send_job(
            &self.app,
            self.label,
            JobPoint::TickStart,
            move |world| scenario.script(world, at),
        ));
    }

    fn received(&mut self, packets: &[OutboundPlayerPacket]) -> [Vec<(i32, Vec<u8>)>; 2] {
        self.sessions.map(|session| {
            let received = replicated(&sent_to(session, packets.to_vec()));
            self.replicated_packets += received.len();
            received
        })
    }

    fn finish(mut self, mut hashes: Vec<u64>) -> Vec<u64> {
        let (hash, loaded) = in_dimension(&mut self.app, self.label, JobPoint::TickEnd, |world| {
            let hash = world_hash(world, Hashed::WithBlocks);
            let mut stages = world.query::<&SectionStage>();
            let loaded = stages
                .iter(world)
                .filter(|stage| **stage == SectionStage::Loaded)
                .count();
            (hash, loaded)
        });
        hashes.push(hash);
        assert!(
            loaded > 0,
            "the world generated nothing, so it compares nothing"
        );
        assert!(
            self.replicated_packets > 0,
            "no client saw the other player, so the packets compare nothing"
        );
        hashes
    }
}

fn run_each_tick(executor: DimensionExecutor, ticks: usize) -> Vec<u64> {
    let mut run = Run::start(WorldPlacement::Inline, executor);
    let mut hashes = Vec::with_capacity(ticks + 1);
    for at in 0..ticks {
        run.script(at);
        let world = send_job(&run.app, run.label, JobPoint::TickEnd, |world| {
            world_hash(world, Hashed::WithoutBlocks)
        });
        let packets = host_app::tick(&mut run.app);
        let mut hasher = DefaultHasher::new();
        let world = world.take().expect("an inline dimension ends its tick");
        world.hash(&mut hasher);
        run.received(&packets).hash(&mut hasher);
        hashes.push(hasher.finish());
    }
    run.finish(hashes)
}

fn is_working(world: &mut World) -> bool {
    let mut stages = world.query::<&SectionStage>();
    !world.resource::<LightLink>().is_idle()
        || stages
            .iter(world)
            .any(|stage| *stage != SectionStage::Loaded)
}

fn settle(run: &mut Run, clients: &mut [Client; 2]) -> u64 {
    let deadline = Instant::now() + PATIENCE;
    let sessions = run.sessions;
    let mut received: [Vec<_>; 2] = Default::default();
    let mut replicated_packets = 0;
    let mut settled = 0;
    let mut quiet = 0;
    while quiet < QUIET_TICKS {
        assert!(Instant::now() < deadline, "the world never settled");
        let (working, views, hash) = in_dimension_to(
            &mut run.app,
            run.label,
            JobPoint::TickEnd,
            move |world| {
                (
                    is_working(world),
                    sessions.map(|session| sent_view(world, session)),
                    world_hash(world, Hashed::WithoutBlocks),
                )
            },
            |app, packets| {
                for (client, (session, all)) in clients
                    .iter_mut()
                    .zip(sessions.into_iter().zip(&mut received))
                {
                    client.receive(app, packets);
                    let new = replicated(&sent_to(session, packets.to_vec()));
                    replicated_packets += new.len();
                    all.extend(new);
                }
            },
        );
        let views_sent = clients
            .iter()
            .zip(views)
            .all(|(client, view)| client.holds_whole_view(view));
        if working || !views_sent || hash != settled {
            quiet = 0;
        }
        quiet += 1;
        settled = hash;
    }
    run.replicated_packets += replicated_packets;
    let mut hasher = DefaultHasher::new();
    settled.hash(&mut hasher);
    received.hash(&mut hasher);
    hasher.finish()
}

fn run_until_settled(worlds: WorldPlacement, executor: DimensionExecutor) -> Vec<u64> {
    let mut run = Run::start(worlds, executor);
    let mut clients = run.sessions.map(Client::new);
    let mut hashes = vec![settle(&mut run, &mut clients)];
    for at in SCRIPTED_TICKS {
        run.script(at);
        hashes.push(settle(&mut run, &mut clients));
    }
    run.finish(hashes)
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

fn assert_runs_match_one_thread(others: &[(WorldPlacement, DimensionExecutor)]) {
    let reference = run_until_settled(WorldPlacement::Inline, DimensionExecutor::Single);
    for &(worlds, executor) in others {
        assert_eq!(
            first_divergence(&reference, &run_until_settled(worlds, executor)),
            None,
            "{worlds:?} with {executor:?} diverges from Inline with Single after the group of actions shown (the last entry holds the blocks)"
        );
    }
}

#[test]
fn the_world_a_tick_produces_does_not_depend_on_the_threads() {
    assert_runs_match_one_thread(&[
        (WorldPlacement::Thread, DimensionExecutor::Single),
        (WorldPlacement::Pool, DimensionExecutor::Single),
    ]);
}

#[test]
fn the_world_a_tick_produces_does_not_depend_on_the_executor() {
    assert_eq!(
        first_divergence(
            &run_each_tick(DimensionExecutor::Single, SHORT_TICKS),
            &run_each_tick(DimensionExecutor::Multi, SHORT_TICKS),
        ),
        None,
        "Multi diverges from Single at the tick shown (the last entry holds the blocks)"
    );
    assert_runs_match_one_thread(&[
        (WorldPlacement::Thread, DimensionExecutor::Multi),
        (WorldPlacement::Pool, DimensionExecutor::Multi),
    ]);
}
