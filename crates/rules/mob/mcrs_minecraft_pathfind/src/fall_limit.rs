use mcrs_minecraft_core::Difficulty;

const SAFE_FALL: i32 = 3;

#[must_use]
pub fn fall_limit(health_above_third: Option<f32>, difficulty: Difficulty) -> i32 {
    let _ = (health_above_third, difficulty);
    SAFE_FALL
}
