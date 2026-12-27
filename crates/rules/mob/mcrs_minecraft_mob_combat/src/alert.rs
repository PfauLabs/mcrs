use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_ai::Candidate;
use mcrs_minecraft_mob_ai::CandidateFlags;
use mcrs_minecraft_mob_ai::TargetCandidates;

use crate::valid_target;

const HEIGHT_REACH: f64 = 10.0;

#[must_use]
pub fn alert_box(feet: DVec3, range: f64) -> Aabb {
    Aabb::new(feet, feet + DVec3::ONE).inflate(DVec3::new(range, HEIGHT_REACH, range))
}

#[must_use]
pub fn receives_alert<C: TargetCandidates + ?Sized>(
    candidates: &C,
    difficulty: Difficulty,
    receiver: &Candidate,
    proposer: EntityUuid,
) -> bool {
    receiver.key != proposer
        && receiver.flags.contains(CandidateFlags::ALIVE)
        && !receiver.flags.contains(CandidateFlags::SPECTATOR)
        && valid_target(candidates, difficulty, receiver.attack_target).is_none()
}
