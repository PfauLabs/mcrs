use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::Part;
use mcrs_minecraft_mob_ai::Candidate;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;

use crate::Sight;
use crate::TargetGoal;
use crate::combat_test::combat_test;
use crate::combat_test::eye_of;
use crate::combat_test::sees;

const UNSEEN_LIMIT: u32 = 30;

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
    pub fn find<W, P>(&self, turn: &Turn<'_, W, P>) -> Option<EntityUuid>
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        if self.interval > 0 && turn.random(self.gate).below(self.interval.div_ceil(2)) != 0 {
            return None;
        }
        let mut after = None;
        loop {
            let (distance, candidate) = self.next_after(turn, after)?;
            if sees(turn, &candidate) {
                return Some(candidate.key);
            }
            after = Some((distance, candidate.key));
        }
    }

    pub fn start(&self, goal: &mut TargetGoal, target: EntityUuid, intents: &mut Intents) {
        goal.start(target, intents);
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

    fn next_after<W, P>(
        &self,
        turn: &Turn<'_, W, P>,
        after: Option<(f64, EntityUuid)>,
    ) -> Option<(f64, Candidate)>
    where
        W: TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let eye = eye_of(turn.view);
        let range = turn.combat.follow_range;
        let mut best: Option<(f64, Candidate)> = None;
        let mut consider = |candidate: Candidate| {
            let distance = candidate.position.distance_squared(eye);
            let rank = (distance, candidate.key);
            if after.is_some_and(|after| rank <= after)
                || best.is_some_and(|(distance, best)| rank >= (distance, best.key))
                || !self.wants(turn, &candidate)
                || !combat_test(turn.view, turn.combat.difficulty, &candidate, Some(range))
            {
                return;
            }
            best = Some((distance, candidate));
        };
        match self.targets {
            TargetSet::Players => turn.players.players().for_each(|row| consider(row.into())),
            TargetSet::Types(types) => {
                let bounds = turn.combat.bounds.inflate(glam::DVec3::splat(range));
                turn.world.each_of_types(bounds, types, consider);
            }
        }
        best
    }

    fn wants<W: ?Sized, P: ?Sized>(&self, turn: &Turn<'_, W, P>, candidate: &Candidate) -> bool {
        match self.filter {
            TargetFilter::Any => true,
            TargetFilter::AngryAt => turn
                .combat
                .anger
                .is_some_and(|anger| anger.target == Some(candidate.key)),
        }
    }
}
