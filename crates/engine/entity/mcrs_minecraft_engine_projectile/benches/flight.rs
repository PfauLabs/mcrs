use std::time::{Duration, Instant};

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Query, ResMut};
use bevy_ecs::world::World;
use criterion::{Criterion, criterion_group, criterion_main};
use glam::{DQuat, DVec3};
use mcrs_minecraft_engine_dimension::{
    CellEntityIds, DimensionPlugins, ENTITY_ID_RANGE_LEN, EntityIdRange,
};
use mcrs_minecraft_engine_entity_motion::{Body, BodyStart};
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_physics_fixtures::{FLOOR, TestScene, use_threads};
use mcrs_minecraft_engine_projectile::{
    Launch, Projectile, ProjectileHit, ProjectilePlugin, projectile_body,
};
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_entity_kind::kind::Arrow;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_physics_fixtures::TestRng;
use mcrs_minecraft_projectile::Flight;

const HALF: i32 = 4;
const MOBS: u32 = 1000;
const SEED: u64 = 11;
const THREADS: usize = 4;
const TURNS: f64 = 0.618_033_988_749_895;
const SPEED: f64 = 1.5;
const RADIUS: f64 = 100.0;
const FIRST_ID: u64 = 1 << 20;
const BODY_HEIGHT: f64 = 0.5;
const WARM_UP: u32 = 40;

#[derive(Resource, Default)]
struct Hits(u32);

fn fly_on(hit: On<ProjectileHit>, mut projectiles: Query<&mut Projectile>, mut hits: ResMut<Hits>) {
    hits.0 += 1;
    if let Ok(mut projectile) = projectiles.get_mut(hit.entity) {
        projectile.resume(hit.velocity);
    }
}

fn launch(world: &mut World, arrow: Entity, index: u32, position: DVec3, along: DVec3) {
    let level = Flight {
        gravity: 0.0,
        air_drag: 1.0,
        ..Flight::ARROW
    };
    let uuid = EntityUuid::from_u128(1 << 64 | u128::from(index));
    let launch = Launch::new(level, position, along * SPEED);
    if let Some(body) = projectile_body(uuid, launch) {
        world.entity_mut(arrow).insert(body);
    }
}

fn add_projectiles(app: &mut App) {
    let mut host = App::new();
    host.add_plugins(ProjectilePlugin);
    let overworld = "minecraft:overworld".parse().expect("a valid name");
    host.world()
        .resource::<DimensionPlugins>()
        .build(&overworld, app.main_mut());
}

struct Volley {
    scene: TestScene,
    arrows: Vec<Entity>,
}

impl Volley {
    fn new(count: u32) -> Self {
        let mut scene = TestScene::new(HALF, 0, 0, SEED);
        scene
            .app
            .add_plugins(EntityMotionReplicationPlugin)
            .init_resource::<Hits>()
            .add_observer(fly_on);
        add_projectiles(&mut scene.app);
        let mut ids = CellEntityIds::default();
        for index in 0..4 {
            let first = FIRST_ID + index * ENTITY_ID_RANGE_LEN;
            if let Some(range) = EntityIdRange::starting_at(first) {
                ids.add(range);
            }
        }
        scene.app.insert_resource(ids);
        let mut rng = TestRng(SEED);
        for index in 1..=MOBS {
            let body = BodyState {
                position: DVec3::new(
                    rng.range(-RADIUS, RADIUS),
                    f64::from(FLOOR),
                    rng.range(-RADIUS, RADIUS),
                ),
                ..BodyState::default()
            };
            scene.spawn(
                EntityId(u64::from(index)),
                EntityUuid::from_u128(u128::from(index)),
                BodyStart::new(body),
                EntityType::Pig,
            );
        }
        let arrows = (0..count)
            .map(|index| {
                let turn = f64::from(index) * TURNS * core::f64::consts::TAU;
                let along = DVec3::new(turn.cos(), 0.0, turn.sin());
                let position = along * RADIUS * (f64::from(index) / f64::from(count)).sqrt()
                    + DVec3::Y * (f64::from(FLOOR) + BODY_HEIGHT);
                let world = scene.app.world_mut();
                let arrow = world.spawn(Arrow).id();
                launch(world, arrow, index, position, along);
                arrow
            })
            .collect();
        let mut volley = Self { scene, arrows };
        for _ in 0..WARM_UP {
            volley.tick();
        }
        volley
    }

    fn tick(&mut self) -> Duration {
        let world = self.scene.app.world_mut();
        for (index, &arrow) in (0..).zip(&self.arrows) {
            let Some(body) = world.get::<Body>(arrow) else {
                continue;
            };
            let position = body.state().position;
            let across = position.with_y(0.0);
            if across.length() > RADIUS + SPEED {
                let position = (across.normalize() * RADIUS).with_y(position.y);
                let along = DQuat::from_rotation_y(TURNS) * -across.normalize();
                launch(world, arrow, index, position, along);
            }
        }
        let _ = world.resource_mut::<TileEvents>().take();
        let start = Instant::now();
        self.scene.step();
        start.elapsed()
    }

    fn hits(&mut self) -> u32 {
        core::mem::take(&mut self.scene.app.world_mut().resource_mut::<Hits>().0)
    }

    fn assert_all_live(&self) {
        let world = self.scene.app.world();
        let live = |&&arrow: &&Entity| world.get::<Body>(arrow).is_some();
        assert_eq!(self.arrows.iter().filter(live).count(), self.arrows.len());
    }
}

fn flight(criterion: &mut Criterion) {
    use_threads(THREADS);
    for count in [0, 500, 5000] {
        let mut volley = Volley::new(count);
        let _ = volley.hits();
        let mut measured = 0_u64;
        criterion.bench_function(
            &format!("tick of {count} projectiles over {MOBS} mobs, {THREADS} threads"),
            |bencher| {
                bencher.iter_custom(|ticks| {
                    measured += ticks;
                    (0..ticks).map(|_| volley.tick()).sum()
                });
            },
        );
        volley.assert_all_live();
        let hits = f64::from(volley.hits()) / measured.max(1) as f64;
        assert_eq!(hits > 0.0, count > 0);
        println!("{count} projectiles: {hits:.1} hits in a tick");
    }
}

criterion_group!(benches, flight);
criterion_main!(benches);
