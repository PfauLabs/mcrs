use bevy_derive::{Deref, DerefMut};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;

#[derive(Resource, Clone, Copy, Debug)]
pub struct LevelEntropy(pub u64);

impl LevelEntropy {
    #[must_use]
    pub fn level_random(self, dimension: &str) -> LevelRandom {
        LevelRandom(XoroshiroRandom::new(self.0).fork_hash(dimension))
    }
}

#[derive(Resource, Deref, DerefMut, Clone, Debug)]
pub struct LevelRandom(pub XoroshiroRandom);

#[cfg(test)]
mod tests {
    use mcrs_minecraft_random::Random;

    use super::LevelEntropy;

    fn draws(entropy: u64, dimension: &str) -> [f64; 4] {
        let mut random = LevelEntropy(entropy).level_random(dimension);
        [(); 4].map(|()| random.next_f64())
    }

    #[test]
    fn dimensions_differ_and_a_fixed_entropy_repeats() {
        assert_eq!(
            draws(7, "minecraft:overworld"),
            draws(7, "minecraft:overworld")
        );
        assert_ne!(
            draws(7, "minecraft:overworld"),
            draws(7, "minecraft:the_nether")
        );
        assert_ne!(
            draws(7, "minecraft:overworld"),
            draws(8, "minecraft:overworld")
        );
    }
}
