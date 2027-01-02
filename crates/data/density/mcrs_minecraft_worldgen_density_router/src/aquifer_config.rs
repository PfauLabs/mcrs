use mcrs_minecraft_random::RandomSource;

pub struct AquiferConfig {
    pub barrier: usize,
    pub floodedness: usize,
    pub spread: usize,
    pub lava: usize,
    pub exclusion: usize,
    pub surface_level: usize,
    pub random: RandomSource,
    pub margin_above: i32,
    pub margin_below: i32,
}

impl AquiferConfig {
    pub(crate) fn margins(barrier_max: f32) -> (i32, i32) {
        let n = f64::from(barrier_max);
        let above = (2.5 * n - 0.5).ceil().clamp(0.0, 5.0);
        let below = (10.0 * n + 3.5).ceil().clamp(1.0, 24.0);
        (above as i32, below as i32)
    }
}
