use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_mob_view::MobView;

use crate::Candidate;

#[must_use]
pub fn can_attack(difficulty: Difficulty, candidate: &Candidate) -> bool {
    let _ = (difficulty, candidate);
    false
}

#[must_use]
pub fn combat_test(
    mob: &MobView,
    difficulty: Difficulty,
    candidate: &Candidate,
    range: Option<f64>,
) -> bool {
    let _ = (mob, range);
    can_attack(difficulty, candidate)
}
