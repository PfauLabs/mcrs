use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_mob_navigation::PathBudget;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_physics_fixtures::TestRng;
use mcrs_minecraft_volume::Denied;

const PIGS: u32 = 200;
const PIG_NODES: usize = 256;
const GOLDEN: u64 = 12_549_669_204_814_247_801;

fn pig_place(index: u32) -> [i32; 3] {
    let index = index as i32;
    [index % 20 * 3 - 30, 0, index / 20 * 6 - 30]
}

fn budget(errands: &mut Errands, searches: usize) {
    errands.scene.app.insert_resource(PathBudget {
        nodes_per_tick: searches * PIG_NODES,
    });
}

#[test]
fn ord_006_two_hundred_orders_of_one_tick_start_ten_a_tick_in_the_order_of_the_uuid() {
    let mut errands = Errands::new(1);
    budget(&mut errands, 10);
    let pigs: Vec<Entity> = (0..PIGS)
        .map(|index| errands.pig((index * 7) % PIGS, pig_place(index)))
        .collect();
    for (index, &pig) in pigs.iter().enumerate() {
        let [x, y, z] = pig_place(index as u32);
        errands.order(pig, Errands::to([x, y, z + 3]), 0);
    }
    let starts: Vec<_> = pigs
        .iter()
        .map(|&pig| errands.position(pig).unwrap())
        .collect();
    let mut first_moves = vec![0; pigs.len()];
    let mut asked = 0;
    for tick in 1..=40 {
        errands.step();
        for (index, &pig) in pigs.iter().enumerate() {
            let walked = errands.position(pig).unwrap().with_y(0.0) != starts[index].with_y(0.0);
            if walked && first_moves[index] == 0 {
                first_moves[index] = tick;
                asked += 1;
            }
        }
    }
    assert_eq!(asked, pigs.len(), "each pig gets its search");
    let first = first_moves.iter().copied().min().unwrap_or_default();
    for (index, tick) in first_moves.into_iter().enumerate() {
        let key = (index as i32 * 7) % PIGS as i32;
        assert_eq!(tick - first, key / 10, "the pig with the UUID {key}");
    }
}

fn crowd_hash() -> Result<u64, Denied> {
    let mut errands = Errands::new(1);
    budget(&mut errands, 16);
    let stone = errands.blocks.stone;
    let mut rng = TestRng(11);
    for _ in 0..200 {
        let x = rng.below(60) as i32 - 30;
        let z = rng.below(60) as i32 - 30;
        errands.fill([x, 0, z], [x, 1, z], stone)?;
    }
    let pigs: Vec<Entity> = (0..PIGS)
        .map(|index| errands.pig(index, pig_place(index)))
        .collect();
    let mut hasher = DefaultHasher::new();
    for tick in 0..160 {
        if tick % 40 == 0 {
            for (index, &pig) in pigs.iter().enumerate() {
                let target = if index % 4 == 0 {
                    let quarry = rng.below(PIGS as usize) as u128;
                    PathTarget::Entity(EntityUuid::from_u128(quarry))
                } else {
                    Errands::to([rng.below(60) as i32 - 30, 0, rng.below(60) as i32 - 30])
                };
                errands.order(pig, target, 1);
            }
            let x = rng.below(60) as i32 - 30;
            errands.fill([x, 0, -20], [x, 1, 20], stone)?;
        }
        errands.step();
    }
    for &pig in &pigs {
        let position = errands.position(pig).unwrap_or_default();
        position.to_array().map(f64::to_bits).hash(&mut hasher);
        errands.progress(pig).hash(&mut hasher);
    }
    Ok(hasher.finish())
}

#[test]
fn det_001_a_crowd_of_paths_ends_on_the_golden_state_on_one_thread() {
    use_threads(1);
    assert_eq!(crowd_hash().unwrap(), GOLDEN);
}

#[test]
fn det_001_a_crowd_of_paths_ends_on_the_golden_state_on_eight_threads() {
    use_threads(8);
    assert_eq!(crowd_hash().unwrap(), GOLDEN);
}
