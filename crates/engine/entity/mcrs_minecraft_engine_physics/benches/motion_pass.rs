use std::ops::ControlFlow;
use std::time::Duration;
use std::time::Instant;

use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPool;
use bevy_tasks::TaskPoolBuilder;
use bevy_tasks::available_parallelism;
use criterion::BatchSize;
use criterion::BenchmarkGroup;
use criterion::Criterion;
use criterion::criterion_group;
use criterion::criterion_main;
use criterion::measurement::WallTime;
use glam::DVec3;
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::Rest;
use mcrs_minecraft_engine_entity_motion::spawn_server_body;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionKind;
use mcrs_minecraft_engine_entity_motion_state::RequestAttempt;
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_physics::EntityMotionPlugin;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_section::{SectionIndex, SectionStates, Ticking};
use mcrs_minecraft_engine_tick::CommandSettle;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::RequestOrder;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_physics_fixtures::TestRng;
use mcrs_minecraft_volume::BlockVolumeMut;
use mcrs_minecraft_volume::Missing;
use mcrs_minecraft_volume::SectionBlocksMut;
use mcrs_minecraft_volume::SectionBox;
use mcrs_minecraft_volume::SectionVolume;
use mcrs_minecraft_volume::VisitOptions;
use mcrs_minecraft_volume::VisitOrder;
use mcrs_minecraft_volume_paletted::PalettedSection;
use mcrs_minecraft_volume_paletted::SparseVolume;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

const SEED: u64 = 11;
const HALF: i32 = 16;
const ITEMS: u32 = 100_000;
const MILLION_HALF: i32 = 50;
const MILLION: u32 = 1_000_000;
const WARM_UP_TICKS: u32 = 400;
const SPAWNS: u32 = 10_000;

fn pool() -> &'static TaskPool {
    ComputeTaskPool::get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(available_parallelism())
            .build()
    })
}

#[derive(Clone, Copy)]
enum Launch {
    All,
    Quarter,
}

impl Launch {
    fn includes(self, key: EntityUuid) -> bool {
        match self {
            Launch::All => true,
            Launch::Quarter => (key.as_u128() >> 2).is_multiple_of(4),
        }
    }
}

trait PassSide {
    fn step(&mut self);
    fn resting(&mut self) -> usize;
    fn launch(&mut self, launch: Launch);
}

type Item = (EntityUuid, BodyState, MotionRow);

fn relaunch(target: Entity, key: EntityUuid, starts: &[BodyState]) -> Option<[BodyRequest; 3]> {
    let start = usize::try_from(key.as_u128())
        .ok()
        .and_then(|at| starts.get(at))?;
    Some(
        [
            BodyWrite::Position(start.position),
            BodyWrite::Velocity(start.velocity),
            BodyWrite::OnGround(start.flags.on_ground),
        ]
        .map(|write| BodyRequest {
            target,
            order: RequestOrder::Arrival,
            write,
            attempt: RequestAttempt::First,
        }),
    )
}

fn spawn_items(world: &mut World, items: &[Item]) {
    let mut commands = world.commands();
    for &(key, body, motion) in items {
        let spawned = commands.spawn((MotionKind(motion), Age::new(0)));
        spawn_server_body(spawned, key, EntityType::Item, BodyStart::other(body));
    }
    world.flush();
}

struct BenchScene {
    blocks: SparseVolume,
    tables: Tables,
    items: Vec<Item>,
}

impl BenchScene {
    fn new(half: i32, items: u32) -> Self {
        let test_blocks = TestBlocks::new();
        let edge = half * 32;
        let mut blocks = SparseVolume::unbounded();
        for z in (-edge / 16)..(edge / 16) {
            for x in (-edge / 16)..(edge / 16) {
                blocks.insert(SectionPos::new(x, -1, z), test_blocks.stone);
                blocks.insert(SectionPos::new(x, 0, z), BlockStateId::AIR);
                blocks.insert(SectionPos::new(x, 1, z), BlockStateId::AIR);
                if let Ok(mut section) = blocks.section_mut(SectionPos::new(x, 0, z)) {
                    let top = u8::try_from(FLOOR - 1).unwrap_or_default();
                    section.fill_box(
                        LocalPos::new(0, 0, 0),
                        LocalPos::new(15, top, 15),
                        test_blocks.stone,
                    );
                }
            }
        }
        let mut rng = TestRng(SEED);
        let range = f64::from(edge) - 1.0;
        let mut items: Vec<Item> = (0..items)
            .map(|index| {
                let key = EntityUuid::from_u128(u128::from(index));
                let x = rng.range(-range, range);
                let z = rng.range(-range, range);
                let body = BodyState {
                    position: DVec3::new(x, f64::from(FLOOR) + rng.range(0.0, 8.0), z),
                    velocity: DVec3::new(rng.range(-0.1, 0.1), 0.2, rng.range(-0.1, 0.1)),
                    ..BodyState::default()
                };
                let motion = MotionRow {
                    lifetime: None,
                    ..MotionRow::item()
                };
                (key, body, motion)
            })
            .collect();
        items.sort_by_key(|(key, body, _)| (TileKey::at(body.position), *key));
        Self {
            blocks,
            tables: Tables::new(test_blocks.table),
            items,
        }
    }
}

struct ComponentsSide {
    app: App,
    starts: Vec<BodyState>,
}

impl ComponentsSide {
    fn new(half: i32, items: u32) -> Self {
        let scene = BenchScene::new(half, items);
        let mut by_key: Vec<&Item> = scene.items.iter().collect();
        by_key.sort_by_key(|(key, _, _)| *key);
        let starts = by_key.iter().map(|(_, body, _)| *body).collect();
        let mut app = App::new();
        app.configure_sets(
            FixedUpdate,
            (
                TickSet::DomainInput,
                TickSet::ClientInput,
                TickSet::Simulate,
                TickSet::WorldWrite,
                TickSet::Project,
                TickSet::Output,
            )
                .chain(),
        )
        .insert_resource(PhysicsTables::new(scene.tables))
        .add_plugins(EntityMotionPlugin);
        let world = app.world_mut();
        let mut index = SectionIndex::new();
        let edge = half.saturating_mul(2);
        let area = SectionBox {
            min: SectionPos::new(-edge, -4, -edge),
            max: SectionPos::new(edge, 3, edge),
        };
        let options = VisitOptions {
            order: VisitOrder::SectionMajor,
            missing: Missing::Skip,
        };
        let _: ControlFlow<()> = scene.blocks.visit_sections(area, options, |at, section| {
            if let Ok(PalettedSection(container)) = section {
                let mut states = SectionStates::homogeneous(BlockStateId::AIR);
                states.0 = container.clone();
                let entity = world.spawn_empty().id();
                index.insert(at, entity);
                index.land(at, entity, ChunkBlocks::new(states), None, Ticking::Static);
            }
            ControlFlow::Continue(())
        });
        world.spawn((Dimension, DimensionTypeConfig::new(-64, 384), index));
        spawn_items(world, &scene.items);
        Self { app, starts }
    }
}

impl PassSide for ComponentsSide {
    fn step(&mut self) {
        self.app.world_mut().run_schedule(FixedFirst);
        self.app.world_mut().run_schedule(FixedUpdate);
    }

    fn resting(&mut self) -> usize {
        let world = self.app.world_mut();
        let mut rests = world.query::<&Rest>();
        rests
            .iter(world)
            .filter(|rest| matches!(rest.state(), RestState::Resting(_)))
            .count()
    }

    fn launch(&mut self, launch: Launch) {
        let world = self.app.world_mut();
        let mut keys = world.query::<(Entity, &EntityUuid)>();
        let requests: Vec<BodyRequest> = (keys.iter(world))
            .filter(|(_, key)| launch.includes(**key))
            .filter_map(|(entity, key)| relaunch(entity, *key, &self.starts))
            .flatten()
            .collect();
        world.write_message_batch(requests);
        world.run_schedule(CommandSettle);
    }
}

fn warm_up(side: &mut impl PassSide) {
    for _ in 0..WARM_UP_TICKS {
        side.step();
    }
}

fn at_rest(criterion: &mut Criterion) {
    let threads = pool().thread_num();
    let mut group = criterion.benchmark_group(format!("100k items at rest, {threads} threads"));
    rest_case(&mut group, "components", ComponentsSide::new(HALF, ITEMS));
    group.finish();
}

fn rest_case(group: &mut BenchmarkGroup<'_, WallTime>, name: &str, mut side: impl PassSide) {
    warm_up(&mut side);
    println!("{name}: {} of {ITEMS} rest", side.resting());
    group.bench_function(name, |bencher| bencher.iter(|| side.step()));
}

fn in_flight(criterion: &mut Criterion) {
    let threads = pool().thread_num();
    let mut group = criterion.benchmark_group(format!("100k items in flight, {threads} threads"));
    flight_case(&mut group, "components", ComponentsSide::new(HALF, ITEMS));
    group.finish();
}

fn flight_case(group: &mut BenchmarkGroup<'_, WallTime>, name: &str, mut side: impl PassSide) {
    warm_up(&mut side);
    group.bench_function(name, |bencher| {
        bencher.iter_custom(|iterations| {
            let mut total = Duration::ZERO;
            for _ in 0..iterations {
                side.launch(Launch::All);
                let start = Instant::now();
                side.step();
                total += start.elapsed();
            }
            total
        });
    });
}

fn million(criterion: &mut Criterion) {
    let threads = pool().thread_num();
    let mut group = criterion.benchmark_group(format!("1M items, 25% awake, {threads} threads"));
    group.sample_size(10);
    million_case(&mut group, "components", || {
        ComponentsSide::new(MILLION_HALF, MILLION)
    });
    group.finish();
}

fn million_case<S: PassSide>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: &str,
    new: impl Fn() -> S,
) {
    let mut scene: Option<S> = None;
    group.bench_function(name, |bencher| {
        let side = scene.get_or_insert_with(|| {
            let mut side = new();
            warm_up(&mut side);
            side.launch(Launch::Quarter);
            println!("1M items, {name}: {} of {MILLION} rest", side.resting());
            side
        });
        bencher.iter_custom(|iterations| {
            let mut total = Duration::ZERO;
            for _ in 0..iterations {
                side.launch(Launch::Quarter);
                let start = Instant::now();
                side.step();
                total += start.elapsed();
            }
            total
        });
    });
}

fn spawns(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("spawn 10k items");
    let items = BenchScene::new(HALF, SPAWNS).items;
    let fresh = || {
        let mut world = World::new();
        world.register_component::<Body>();
        world.register_component::<MotionKind>();
        world
    };
    group.bench_function("components spawn_body", |bencher| {
        bencher.iter_batched(
            fresh,
            |mut world| {
                spawn_items(&mut world, &items);
                world
            },
            BatchSize::LargeInput,
        );
    });
    group.finish();
}

criterion_group!(benches, at_rest, in_flight, million, spawns);
criterion_main!(benches);
