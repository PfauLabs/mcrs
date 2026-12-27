use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::EntityUuid;

use crate::Candidate;
use crate::CandidateFlags;

const HEIGHT_REACH: f64 = 10.0;

#[must_use]
pub fn alert_box(feet: DVec3, range: f64) -> Aabb {
    Aabb::new(feet, feet + DVec3::ONE).inflate(DVec3::new(range, HEIGHT_REACH, range))
}

#[must_use]
pub fn receives_alert(receiver: &Candidate, proposer: EntityUuid) -> bool {
    receiver.key != proposer && !receiver.flags.contains(CandidateFlags::HAS_ATTACK_TARGET)
}
