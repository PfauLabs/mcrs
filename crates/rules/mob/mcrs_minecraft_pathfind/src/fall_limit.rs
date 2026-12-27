use mcrs_minecraft_core::Difficulty;

pub(crate) const SAFE_FALL: i32 = 3;

const SPARE_HEALTH_SHARE: f32 = 0.33;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FighterHealth {
    pub health: f32,
    pub max_health: f64,
}

#[must_use]
pub fn fall_limit(fighter: Option<FighterHealth>, difficulty: Difficulty) -> i32 {
    let Some(FighterHealth { health, max_health }) = fighter else {
        return SAFE_FALL;
    };
    let spare = health - max_health as f32 * SPARE_HEALTH_SHARE;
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
