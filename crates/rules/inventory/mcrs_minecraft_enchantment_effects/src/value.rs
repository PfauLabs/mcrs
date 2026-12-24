use mcrs_minecraft_enchantment_file::ValueEffect;
use mcrs_minecraft_random::Random;

pub(crate) fn apply_value_effect<R: Random>(
    _effect: &ValueEffect,
    _level: i32,
    input: f32,
    _random: &mut R,
) -> f32 {
    input
}
