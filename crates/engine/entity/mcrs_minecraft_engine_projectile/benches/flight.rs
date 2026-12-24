use std::time::{Duration, Instant};

use bevy_ecs::entity::Entity;
use criterion::{Criterion, criterion_group, criterion_main};
use glam::DVec3;
use mcrs_minecraft_engine_dimension::{CellEntityIds, ENTITY_ID_RANGE_LEN, EntityIdRange};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_physics_fixtures::{FLOOR, TestScene, use_threads};
use mcrs_minecraft_engine_projectile::{Launch, ProjectilePlugin, projectile_body};
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::Arrow;
use mcrs_minecraft_projectile::Flight;

const HALF: i32 = 4;
const MOBS: u32 = 1000;
const SEED: u64 = 11;
const THREADS: usize = 4;
const TURNS: f64 = 0.618_033_988_749_895;
const SPEED: f64 = 1.5;
const RADIUS: f64 = 100.0;
const FIRST_ID: u64 = 1 << 20;

struct Volley {
    scene: TestScene,
    arrows: Vec<Entity>,
}

impl Volley {
    fn new(count: u32) -> Self {
        let mut scene = TestScene::at_rest(HALF, MOBS, SEED);
        scene
            .app
            .add_plugins((EntityMotionReplicationPlugin, ProjectilePlugin));
        let mut ids = CellEntityIds::default();
        for index in 0..4 {
            let first = FIRST_ID + index * ENTITY_ID_RANGE_LEN;
            if let Some(range) = EntityIdRange::starting_at(first) {
                ids.add(range);
            }
        }
        scene.app.insert_resource(ids);
        let level = Flight {
            gravity: 0.0,
            air_drag: 1.0,
            ..Flight::ARROW
        };
        let arrows = (0..count)
            .map(|index| {
                let turn = f64::from(index) * TURNS * core::f64::consts::TAU;
                let along = DVec3::new(turn.cos(), 0.0, turn.sin());
                let position = along * RADIUS * (f64::from(index) / f64::from(count)).sqrt()
                    + DVec3::Y * (f64::from(FLOOR) + 3.0);
                let launch = Launch {
                    lifetime: u32::MAX,
                    ..Launch::new(level, position, along * SPEED)
                };
                let uuid = EntityUuid::from_u128(1 << 64 | u128::from(index));
                let world = scene.app.world_mut();
                world.spawn((Arrow, projectile_body(uuid, launch))).id()
            })
            .collect();
        let mut volley = Self { scene, arrows };
        for _ in 0..20 {
            volley.tick();
        }
        volley
    }

    fn tick(&mut self) -> Duration {
        let world = self.scene.app.world_mut();
        for &arrow in &self.arrows {
            if let Some(mut body) = world.get_mut::<Body>(arrow) {
                body.step().velocity *= -1.0;
            }
        }
        let _ = world.resource_mut::<TileEvents>().take();
        let start = Instant::now();
        self.scene.step();
        start.elapsed()
    }

    fn assert_all_fly(&mut self) {
        let positions = |volley: &Self| -> Vec<DVec3> {
            let world = volley.scene.app.world();
            let position = |&arrow| Some(world.get::<Body>(arrow)?.state().position);
            volley.arrows.iter().filter_map(position).collect()
        };
        let before = positions(self);
        self.tick();
        assert_eq!(before.len(), self.arrows.len());
        for (before, after) in before.iter().zip(positions(self)) {
            assert!((before.distance(after) - SPEED).abs() < 1.0E-6);
        }
    }
}

fn flight(criterion: &mut Criterion) {
    use_threads(THREADS);
    for count in [0, 500, 5000] {
        let mut volley = Volley::new(count);
        criterion.bench_function(
            &format!("tick of {count} projectiles over {MOBS} mobs, {THREADS} threads"),
            |bencher| {
                bencher.iter_custom(|ticks| (0..ticks).map(|_| volley.tick()).sum());
            },
        );
        volley.assert_all_fly();
    }
}

criterion_group!(benches, flight);
criterion_main!(benches);
