use mcrs_minecraft_core::Difficulty;

const SAFE_FALL: i32 = 3;

#[must_use]
pub fn fall_limit(health_above_third: Option<f32>, difficulty: Difficulty) -> i32 {
    let Some(spare) = health_above_third else {
        return SAFE_FALL;
    };
    let steps_below_hard = match difficulty {
        Difficulty::Peaceful => 3,
        Difficulty::Easy => 2,
        Difficulty::Normal => 1,
        Difficulty::Hard => 0,
    };
    (spare as i32)
        .saturating_sub(steps_below_hard * 4)
        .max(0)
        .saturating_add(SAFE_FALL)
}
