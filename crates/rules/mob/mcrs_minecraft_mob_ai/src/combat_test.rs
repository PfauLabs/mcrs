use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_view::MobView;

use crate::Candidate;
use crate::GoalWorld;
use crate::TargetCandidates;
use crate::TargetFlags;
use crate::Turn;
use crate::visible_reach;

const ALERT_HEIGHT_REACH: f64 = 10.0;

pub(crate) fn can_attack(difficulty: Difficulty, candidate: &Candidate) -> bool {
    candidate.kind != EntityType::Ghast
        && !(candidate.kind == EntityType::Player && difficulty == Difficulty::Peaceful)
        && !candidate.flags.contains(TargetFlags::INVULNERABLE)
}

#[must_use]
pub fn is_valid_target(difficulty: Difficulty, target: &Candidate) -> bool {
    !target.flags.contains(TargetFlags::SPECTATOR) && can_attack(difficulty, target)
}

pub(crate) fn combat_test(
    mob: &MobView,
    difficulty: Difficulty,
    candidate: &Candidate,
    range: Option<f64>,
) -> bool {
    candidate.key != mob.key
        && candidate.flags.is_qualified()
        && can_attack(difficulty, candidate)
        && range.is_none_or(|range| {
            let reach = visible_reach(range, candidate.visibility);
            candidate.position.distance_squared(mob.position) <= reach * reach
        })
}

pub(crate) fn sees<W, P>(turn: &Turn<'_, W, P>, candidate: &Candidate) -> bool
where
    W: GoalWorld + ?Sized,
    P: ?Sized,
{
    turn.world.line_of_sight(turn.view.eye(), candidate.eye())
}

#[must_use]
pub fn alert_box(feet: DVec3, range: f64) -> Aabb {
    Aabb::new(feet, feet + DVec3::ONE).inflate(DVec3::new(range, ALERT_HEIGHT_REACH, range))
}

#[must_use]
pub fn receives_alert<C: TargetCandidates + ?Sized>(
    candidates: &C,
    difficulty: Difficulty,
    receiver: &Candidate,
    proposer: EntityUuid,
) -> bool {
    receiver.key != proposer
        && receiver.flags.is_qualified()
        && !receiver
            .attack_target
            .and_then(|key| candidates.candidate(key))
            .is_some_and(|target| is_valid_target(difficulty, &target))
}
