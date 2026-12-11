use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;

pub fn random_direction(rng: &mut WorldgenRandom) -> Direction {
    Direction::ALL
        .get(rng.next_i32_bound(6) as usize)
        .copied()
        .unwrap_or(Direction::Down)
}
