use std::time::Duration;
use std::time::Instant;

use bevy_ecs::entity::Entity;
use criterion::Criterion;
use criterion::criterion_group;
use criterion::criterion_main;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_navigation::PathBudget;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_engine_physics_fixtures::still_ai;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_mob_view::PathOrder;

const PIGS: u32 = 2_000;
const PIG_NODES: usize = 256;
const ROW: u32 = 50;

#[derive(Clone, Copy)]
enum Target {
    None,
    Near,
    OutOfRange,
}

fn place(index: u32) -> [i32; 3] {
    [
        (index % ROW * 2) as i32 - 50,
        0,
        (index / ROW * 2) as i32 - 40,
    ]
}

fn crowd(searches: usize) -> (Errands, Vec<Entity>) {
    let mut errands = Errands::new(2);
    errands
        .scene
        .app
        .add_plugins(MobAiPlugin::new(still_ai, PANIC_CAUSES))
        .insert_resource(PathBudget {
            nodes_per_tick: searches * PIG_NODES,
        });
    let pigs = (0..PIGS)
        .map(|index| errands.pig(index, place(index)))
        .collect();
    errands.steps(10);
    (errands, pigs)
}

fn order_all(errands: &mut Errands, pigs: &[Entity], target: Target, round: u64) {
    let distance = match target {
        Target::None => return,
        Target::Near => 8,
        Target::OutOfRange => 24,
    };
    let aside = i32::from((round / 2).is_multiple_of(2));
    for (index, &pig) in pigs.iter().enumerate() {
        let [x, y, z] = place(index as u32);
        let ahead = if z < 0 { distance } else { -distance };
        let mut order = PathOrder::to(Errands::to([x + aside, y, z + ahead]));
        order.reach = 0;
        order.speed_modifier = 0.0;
        errands.go(pig, order);
    }
}

fn tick(iterations: u64, searches: usize, target: Target) -> Duration {
    let (mut errands, pigs) = crowd(searches);
    let mut spent = Duration::ZERO;
    for round in 0..iterations {
        order_all(&mut errands, &pigs, target, round);
        let start = Instant::now();
        errands.step();
        spent += start.elapsed();
    }
    spent
}

fn navigation(criterion: &mut Criterion) {
    use_threads(threads());
    let mut group = criterion.benchmark_group(format!("tick of 2000 pigs, {} threads", threads()));
    group.sample_size(20);
    for (name, searches, target) in [
        ("no order", 64, Target::None),
        ("1 search of a block out of range", 1, Target::OutOfRange),
        ("64 searches of a near block", 64, Target::Near),
        (
            "64 searches of a block out of range",
            64,
            Target::OutOfRange,
        ),
        (
            "256 searches of a block out of range",
            256,
            Target::OutOfRange,
        ),
    ] {
        group.bench_function(name, |bencher| {
            bencher.iter_custom(|iterations| tick(iterations, searches, target));
        });
    }
    group.finish();
}

fn threads() -> usize {
    std::env::var("MCRS_BENCH_THREADS")
        .ok()
        .and_then(|threads| threads.parse().ok())
        .unwrap_or(1)
}

criterion_group!(benches, navigation);
criterion_main!(benches);
