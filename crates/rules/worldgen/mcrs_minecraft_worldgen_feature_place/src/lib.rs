pub mod bamboo;
pub mod blob;
pub mod block_column;
pub mod block_pile;
pub mod chorus_plant;
pub mod coral;
pub mod crevasse;
pub mod end;
pub mod fallen_tree;
pub mod fill_layer;
pub mod geode;
pub mod huge_fungus;
pub mod huge_mushroom;
pub mod iceberg;
pub mod lake;
pub mod mossy_carpet;
pub mod multiface_growth;
pub mod neighbor_spread;
pub mod ore_beta;
pub mod ore_modern;
pub mod patch;
pub mod projected_patchy_square;
pub mod replace_single_block;
pub mod room;
pub mod root_system;
pub mod scattered_ore;
pub mod sculk_patch;
pub mod simple_block;
pub mod single_block_pillar;
pub mod speleothem;
pub mod speleothem_single;
pub mod spike;
pub mod spring;
pub mod stepped_column;
pub mod tables;
pub mod terrain_skin;
pub mod tree;
pub mod vines;

use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;

pub fn random_direction(rng: &mut WorldgenRandom) -> Direction {
    Direction::ALL
        .get(rng.next_i32_bound(6) as usize)
        .copied()
        .unwrap_or(Direction::Down)
}

pub fn face_bit(direction: Direction) -> u8 {
    1 << direction as u8
}
