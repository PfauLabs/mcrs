use std::time::Duration;
use std::time::Instant;

use bevy_tasks::available_parallelism;
use criterion::BatchSize;
use criterion::Criterion;
use criterion::criterion_group;
use criterion::criterion_main;
use glam::DVec3;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_physics_fixtures::TestRng;

const WARM_UP_TICKS: u32 = 100;
const SEED: u64 = 11;
const SPREAD_HALF: i32 = 16;
const MOBS: u32 = 100_000;
const CROWD: u32 = 1000;

fn threads() -> usize {
    let threads = std::env::var("MCRS_BENCH_THREADS")
        .ok()
        .and_then(|threads| threads.parse().ok())
        .unwrap_or_else(available_parallelism);
    use_threads(threads);
    threads
}

fn warm(mut scene: TestScene) -> TestScene {
    for _ in 0..WARM_UP_TICKS {
        scene.steer();
        scene.step();
    }
    scene
}

fn entity_pass(criterion: &mut Criterion) {
    let threads = threads();
    let mut scene = warm(TestScene::new(16, 50_000, 50_000, SEED));
    criterion.bench_function(
        &format!("tick of 100k items and walkers, {threads} threads"),
        |bencher| bencher.iter(|| scene.step()),
    );
}

fn spread(criterion: &mut Criterion) {
    let threads = threads();
    let mut scene = warm(TestScene::spread(SPREAD_HALF, MOBS, SEED));
    criterion.bench_function(
        &format!("spread tick of 100k mobs, {threads} threads"),
        |bencher| {
            bencher.iter_custom(|iterations| {
                let mut total = Duration::ZERO;
                for _ in 0..iterations {
                    scene.steer();
                    let start = Instant::now();
                    scene.step();
                    total += start.elapsed();
                }
                total
            });
        },
    );
}

fn pens(criterion: &mut Criterion) {
    let threads = threads();
    let mut scene = warm(TestScene::pens(MOBS, SEED));
    criterion.bench_function(
        &format!("pens tick of 100k mobs, {threads} threads"),
        |bencher| bencher.iter(|| scene.step()),
    );
}

fn at_rest(criterion: &mut Criterion) {
    let threads = threads();
    let mut scene = warm(TestScene::at_rest(SPREAD_HALF, MOBS, SEED));
    criterion.bench_function(
        &format!("at rest tick of 100k mobs, {threads} threads"),
        |bencher| bencher.iter(|| scene.step()),
    );
}

fn at_rest_with_input(criterion: &mut Criterion) {
    let threads = threads();
    let mut scene = warm(TestScene::at_rest_with_input(SPREAD_HALF, MOBS, SEED));
    criterion.bench_function(
        &format!("at rest tick of 100k mobs with input and AI, {threads} threads"),
        |bencher| bencher.iter(|| scene.step()),
    );
}

fn crowded_section() -> TestScene {
    let mut scene = TestScene::new(1, 0, 0, SEED);
    let mut rng = TestRng(SEED);
    for index in 0..CROWD {
        let position = DVec3::new(rng.range(0.5, 15.5), f64::from(FLOOR), rng.range(0.5, 15.5));
        scene.spawn(
            EntityId(index),
            EntityUuid::from_u128(u128::from(index)),
            BodyStart::new(BodyState {
                position,
                ..BodyState::default()
            }),
            EntityType::Zombie,
        );
    }
    scene.step();
    scene
}

fn push(criterion: &mut Criterion) {
    let threads = threads();
    criterion.bench_function(
        &format!("push tick of 1000 mobs in one section, {threads} threads"),
        |bencher| {
            bencher.iter_batched_ref(crowded_section, TestScene::step, BatchSize::PerIteration);
        },
    );
}

criterion_group!(
    benches,
    entity_pass,
    spread,
    pens,
    at_rest,
    at_rest_with_input,
    push
);
criterion_main!(benches);
