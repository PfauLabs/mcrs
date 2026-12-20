use std::time::Duration;
use std::time::Instant;

use bevy_app::FixedUpdate;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::ResMut;
use bevy_tasks::available_parallelism;
use criterion::Criterion;
use criterion::criterion_group;
use criterion::criterion_main;
use mcrs_minecraft_engine_entity_motion::BodyStartError;
use mcrs_minecraft_engine_entity_motion_state::MotionRelease;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::use_threads;

const WARM_UP_TICKS: u32 = 100;
const SEED: u64 = 11;
const SPREAD_HALF: i32 = 16;
const MOBS: u32 = 100_000;

fn threads() -> usize {
    let threads = std::env::var("MCRS_BENCH_THREADS")
        .ok()
        .and_then(|threads| threads.parse().ok())
        .unwrap_or_else(available_parallelism);
    use_threads(threads);
    threads
}

fn built(scene: Result<TestScene, BodyStartError>) -> Option<TestScene> {
    scene
        .inspect_err(|error| tracing::error!(%error, "a bench scene refuses a pig"))
        .ok()
}

fn warm(mut scene: TestScene) -> TestScene {
    for _ in 0..WARM_UP_TICKS {
        scene.steer();
        scene.step();
    }
    scene
}

#[derive(Resource, Default)]
struct RebuildClock {
    start: Option<Instant>,
    spent: Duration,
}

fn start_rebuild(mut clock: ResMut<RebuildClock>) {
    clock.start = Some(Instant::now());
}

fn end_rebuild(mut clock: ResMut<RebuildClock>) {
    if let Some(start) = clock.start.take() {
        clock.spent += start.elapsed();
    }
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
    let Some(mut scene) = built(TestScene::spread(SPREAD_HALF, MOBS, SEED)).map(warm) else {
        return;
    };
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
    let Some(mut scene) = built(TestScene::pens(MOBS, SEED)).map(warm) else {
        return;
    };
    criterion.bench_function(
        &format!("pens tick of 100k mobs, {threads} threads"),
        |bencher| bencher.iter(|| scene.step()),
    );
}

fn at_rest(criterion: &mut Criterion) {
    let threads = threads();
    let Some(mut scene) = built(TestScene::at_rest(SPREAD_HALF, MOBS, SEED)).map(warm) else {
        return;
    };
    criterion.bench_function(
        &format!("at rest tick of 100k mobs, {threads} threads"),
        |bencher| bencher.iter(|| scene.step()),
    );
}

fn at_rest_with_input(criterion: &mut Criterion) {
    let threads = threads();
    let Some(mut scene) = built(TestScene::at_rest_with_input(SPREAD_HALF, MOBS, SEED)).map(warm)
    else {
        return;
    };
    criterion.bench_function(
        &format!("at rest tick of 100k mobs with input and AI, {threads} threads"),
        |bencher| bencher.iter(|| scene.step()),
    );
}

fn rebuild(criterion: &mut Criterion) {
    let threads = threads();
    let Some(mut scene) = built(TestScene::spread(SPREAD_HALF, MOBS, SEED)) else {
        return;
    };
    scene.app.init_resource::<RebuildClock>();
    scene.app.add_systems(
        FixedUpdate,
        (
            start_rebuild.in_set(MotionRelease),
            end_rebuild.in_set(MotionSteps),
        ),
    );
    let mut scene = warm(scene);
    criterion.bench_function(
        &format!("rebuild alone of 100k rows of the spread tick, {threads} threads"),
        |bencher| {
            bencher.iter_custom(|iterations| {
                scene.app.world_mut().resource_mut::<RebuildClock>().spent = Duration::ZERO;
                for _ in 0..iterations {
                    scene.steer();
                    scene.step();
                }
                scene.app.world().resource::<RebuildClock>().spent
            });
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
    rebuild
);
criterion_main!(benches);
