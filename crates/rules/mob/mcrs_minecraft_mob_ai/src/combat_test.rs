use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::AiScratch;
use crate::Candidate;
use crate::CandidateState;
use crate::GoalWorld;
use crate::TargetCandidates;
use crate::Turn;
use crate::visible_reach;

const ALERT_HEIGHT_REACH: f64 = 10.0;

fn can_attack(difficulty: Difficulty, candidate: &Candidate) -> bool {
    candidate.kind != EntityType::Ghast
        && !(candidate.kind == EntityType::Player && difficulty == Difficulty::Peaceful)
        && !candidate.state.contains(CandidateState::INVULNERABLE)
}

#[must_use]
pub fn is_valid_target(difficulty: Difficulty, target: &Candidate) -> bool {
    target.state.is_qualified() && can_attack(difficulty, target)
}

fn combat_test(
    key: EntityUuid,
    position: DVec3,
    difficulty: Difficulty,
    candidate: &Candidate,
    range: Option<f64>,
) -> bool {
    candidate.key != key
        && is_valid_target(difficulty, candidate)
        && range.is_none_or(|range| {
            let reach = visible_reach(range, candidate.visibility);
            candidate.position.distance_squared(position) <= reach * reach
        })
}

pub(crate) fn passes_combat_test<W: ?Sized, P: ?Sized>(
    turn: &Turn<'_, W, P>,
    candidate: &Candidate,
    range: Option<f64>,
) -> bool {
    combat_test(
        turn.view.key,
        turn.view.position,
        turn.combat.difficulty,
        candidate,
        range,
    )
}

pub(crate) fn sees<W, P>(turn: &Turn<'_, W, P>, candidate: &Candidate) -> bool
where
    W: GoalWorld + ?Sized,
    P: ?Sized,
{
    turn.world.line_of_sight(turn.view.eye(), candidate.eye())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seeker {
    pub key: EntityUuid,
    pub position: DVec3,
    pub eye: DVec3,
    pub bounds: Aabb,
    pub difficulty: Difficulty,
    pub range: f64,
}

#[must_use]
pub fn nearest_target<W: GoalWorld + TargetCandidates + ?Sized>(
    world: &W,
    seeker: &Seeker,
    types: &[EntityType],
    accepts: impl Fn(&Candidate) -> bool,
    scratch: &mut AiScratch,
) -> Option<EntityUuid> {
    let found = &mut scratch.targets;
    found.clear();
    let bounds = seeker.bounds.inflate(DVec3::splat(seeker.range));
    world.each_of_types(bounds, types, |candidate| {
        if combat_test(
            seeker.key,
            seeker.position,
            seeker.difficulty,
            &candidate,
            Some(seeker.range),
        ) && accepts(&candidate)
        {
            found.push((candidate.position.distance_squared(seeker.eye), candidate));
        }
    });
    found.sort_unstable_by(|(near, a), (far, b)| near.total_cmp(far).then(a.key.cmp(&b.key)));
    found
        .iter()
        .find(|(_, candidate)| world.line_of_sight(seeker.eye, candidate.eye()))
        .map(|(_, candidate)| candidate.key)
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
    attacker: EntityUuid,
) -> bool {
    receiver.key != proposer
        && receiver.key != attacker
        && receiver.state.is_qualified()
        && !receiver
            .attack_target
            .and_then(|key| candidates.candidate(key))
            .is_some_and(|target| is_valid_target(difficulty, &target))
}
