use glam::DVec3;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::Candidate;
use mcrs_minecraft_mob_ai::CandidateFlags;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::MobView;

const SIGHT_REACH: f64 = 128.0;

const LEAST_VISIBLE_REACH: f64 = 2.0;

fn can_attack(difficulty: Difficulty, candidate: &Candidate) -> bool {
    candidate.kind != EntityType::Ghast
        && !(candidate.kind == EntityType::Player && difficulty == Difficulty::Peaceful)
        && !candidate.flags.contains(CandidateFlags::INVULNERABLE)
}

#[must_use]
pub fn valid_target<C: TargetCandidates + ?Sized>(
    candidates: &C,
    difficulty: Difficulty,
    stored: Option<EntityUuid>,
) -> Option<EntityUuid> {
    let target = candidates.candidate(stored?)?;
    (!target.flags.contains(CandidateFlags::SPECTATOR) && can_attack(difficulty, &target))
        .then_some(target.key)
}

pub(crate) fn combat_test(
    mob: &MobView,
    difficulty: Difficulty,
    candidate: &Candidate,
    range: Option<f64>,
) -> bool {
    candidate.key != mob.key
        && candidate.flags.contains(CandidateFlags::ALIVE)
        && !candidate.flags.contains(CandidateFlags::SPECTATOR)
        && can_attack(difficulty, candidate)
        && range.is_none_or(|range| {
            let reach = (range * f64::from(candidate.visibility)).max(LEAST_VISIBLE_REACH);
            candidate.position.distance_squared(mob.position) <= reach * reach
        })
}

pub(crate) fn still_attackable(difficulty: Difficulty, candidate: &Candidate) -> bool {
    can_attack(difficulty, candidate)
        && (candidate.kind != EntityType::Player || candidate.flags.contains(CandidateFlags::ALIVE))
}

pub(crate) fn eye_of(mob: &MobView) -> DVec3 {
    mob.position + DVec3::Y * f64::from(mob.eye_height)
}

pub(crate) fn sees<W, P>(turn: &Turn<'_, W, P>, candidate: &Candidate) -> bool
where
    W: GoalWorld + ?Sized,
    P: ?Sized,
{
    let (from, to) = (eye_of(turn.view), candidate.eye());
    from.distance_squared(to) <= SIGHT_REACH * SIGHT_REACH && turn.world.line_of_sight(from, to)
}
