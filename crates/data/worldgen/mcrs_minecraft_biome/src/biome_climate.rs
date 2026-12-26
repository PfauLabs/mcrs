use std::sync::LazyLock;

use mcrs_minecraft_noise::simplex::SimplexNoise;
use mcrs_minecraft_noise::stack::NoiseStack;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_voxel::BlockPos;

static BIOME_INFO_NOISE: LazyLock<SimplexNoise> =
    LazyLock::new(|| SimplexNoise::from_random_at_origin(&mut LegacyRandom::new(2345)));

static TEMPERATURE_NOISE: LazyLock<SimplexNoise> =
    LazyLock::new(|| SimplexNoise::from_random_at_origin(&mut LegacyRandom::new(1234)));

static FROZEN_TEMPERATURE_NOISE: LazyLock<NoiseStack<SimplexNoise>> = LazyLock::new(|| {
    let mut random = LegacyRandom::new(3456);
    let mut builder = NoiseStack::builder();
    builder
        .add(
            SimplexNoise::from_random_at_origin(&mut random),
            1.0,
            0.14285715,
        )
        .add(
            SimplexNoise::from_random_at_origin(&mut random),
            0.5,
            0.2857143,
        )
        .add(
            SimplexNoise::from_random_at_origin(&mut random),
            0.25,
            0.5714286,
        );
    builder.build()
});

pub fn biome_info_noise(x: f64, z: f64) -> f64 {
    f64::from(BIOME_INFO_NOISE.sample_2d(x, z, 1.0, 1.0) as f32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiomeClimate {
    pub base_temperature: f32,
    pub frozen: bool,
    pub has_precipitation: bool,
}

const RAIN_TEMPERATURE: f32 = 0.15;

#[must_use]
pub fn is_warm_enough_to_rain(climate: &BiomeClimate, pos: BlockPos, sea_level: i32) -> bool {
    temperature(climate, pos, sea_level) >= RAIN_TEMPERATURE
}

pub fn temperature(climate: &BiomeClimate, pos: BlockPos, sea_level: i32) -> f32 {
    let adjusted = if climate.frozen {
        frozen_temperature(pos, climate.base_temperature)
    } else {
        climate.base_temperature
    };
    let snow_level = sea_level + 17;
    if pos.y <= snow_level {
        return adjusted;
    }
    let variation = TEMPERATURE_NOISE.sample_2d(
        f64::from(pos.x as f32 / 8.0),
        f64::from(pos.z as f32 / 8.0),
        1.0,
        1.0,
    ) as f32
        * 8.0;
    adjusted - (variation + pos.y as f32 - snow_level as f32) * 0.05 / 40.0
}

fn frozen_temperature(pos: BlockPos, base_temperature: f32) -> f32 {
    let large = f64::from(
        FROZEN_TEMPERATURE_NOISE.get(f64::from(pos.x) * 0.05, 0.0, f64::from(pos.z) * 0.05) * 7.0,
    );
    let edge = biome_info_noise(f64::from(pos.x) * 0.2, f64::from(pos.z) * 0.2);
    if large + edge < 0.3 {
        let small = biome_info_noise(f64::from(pos.x) * 0.09, f64::from(pos.z) * 0.09);
        if small < 0.8 {
            return 0.2;
        }
    }
    base_temperature
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_count_noise_is_the_fixed_field() {
        assert_eq!(biome_info_noise(0.0, 0.0), 0.0);
        assert_eq!(
            biome_info_noise(100.0 / 200.0, 300.0 / 200.0),
            0.435_083_717_107_772_8
        );
        assert_eq!(biome_info_noise(-1.2, 3.7), 0.302_165_716_886_520_4);
    }
}
