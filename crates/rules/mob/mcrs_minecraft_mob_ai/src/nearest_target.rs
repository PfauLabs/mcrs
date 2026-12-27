use crate::Candidate;
use crate::GoalWorld;
use crate::PlayerRows;
use crate::TargetCandidates;
use crate::Turn;
use alloc::vec::Vec;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::Part;

use crate::Sight;
use crate::TargetGoal;
use crate::combat_test::combat_test;
use crate::combat_test::sees;

const UNSEEN_LIMIT: u32 = 30;

#[derive(Debug, Default)]
pub struct TargetScratch(Vec<(f64, Candidate)>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearestTarget {
    pub targets: TargetSet,
    pub interval: u32,
    pub filter: TargetFilter,
    pub keep: Keep,
    pub gate: Part,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetSet {
    Players,
    Types(&'static [EntityType]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetFilter {
    Any,
    AngryAt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Keep {
    Unseen(Sight),
    Retest,
}

impl NearestTarget {
    #[must_use]
    pub fn find<W, P>(
        &self,
        turn: &Turn<'_, W, P>,
        scratch: &mut TargetScratch,
    ) -> Option<EntityUuid>
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        if self.interval > 0 && turn.random(self.gate).below(self.interval.div_ceil(2)) != 0 {
            return None;
        }
        if self.filter == TargetFilter::AngryAt {
            return self.find_angry_at(turn);
        }
        let eye = turn.view.eye();
        let range = turn.combat.follow_range;
        let found = &mut scratch.0;
        found.clear();
        let mut consider = |candidate: Candidate| {
            if combat_test(turn.view, turn.combat.difficulty, &candidate, Some(range)) {
                found.push((candidate.position.distance_squared(eye), candidate));
            }
        };
        match self.targets {
            TargetSet::Players => turn.players.players().for_each(|row| consider(row.into())),
            TargetSet::Types(types) => {
                let bounds = turn.combat.bounds.inflate(DVec3::splat(range));
                turn.world.each_of_types(bounds, types, consider);
            }
        }
        found.sort_unstable_by(|(near, a), (far, b)| near.total_cmp(far).then(a.key.cmp(&b.key)));
        found
            .iter()
            .find(|(_, candidate)| sees(turn, candidate))
            .map(|(_, candidate)| candidate.key)
    }

    fn find_angry_at<W, P>(&self, turn: &Turn<'_, W, P>) -> Option<EntityUuid>
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        let candidate = turn.world.candidate(turn.combat.angry_at?)?;
        let in_set = match self.targets {
            TargetSet::Players => candidate.kind == EntityType::Player,
            TargetSet::Types(types) => types.contains(&candidate.kind),
        };
        let range = Some(turn.combat.follow_range);
        (in_set
            && combat_test(turn.view, turn.combat.difficulty, &candidate, range)
            && sees(turn, &candidate))
        .then_some(candidate.key)
    }

    pub fn can_continue<W, P>(&self, turn: &Turn<'_, W, P>, goal: &mut TargetGoal) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        match self.keep {
            Keep::Unseen(sight) => goal.can_continue(turn, sight, UNSEEN_LIMIT),
            Keep::Retest => {
                goal.holds(turn)
                    && goal
                        .target()
                        .and_then(|key| turn.world.candidate(key))
                        .is_some_and(|target| {
                            let range = Some(turn.combat.follow_range);
                            combat_test(turn.view, turn.combat.difficulty, &target, range)
                                && sees(turn, &target)
                        })
            }
        }
    }
}
