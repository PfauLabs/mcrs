use crate::AiScratch;
use crate::AngryAt;
use crate::Candidate;
use crate::CombatFacts;
use crate::GoalWorld;
use crate::PlayerRows;
use crate::TargetCandidates;
use crate::Turn;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::Part;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::TargetGoalKind;

use crate::Seeker;
use crate::Sight;
use crate::combat_test::nearest_target;
use crate::combat_test::passes_combat_test;
use crate::combat_test::sees;
use crate::target_goal::TargetGoal;

const UNSEEN_LIMIT: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NearestTarget {
    types: &'static [EntityType],
    condition: TargetCondition,
    interval: u32,
    keep: Keep,
    gate: Part,
    base: TargetGoal,
    found: Option<EntityUuid>,
    accepted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetCondition {
    Any,
    AngryAt,
}

impl TargetCondition {
    fn admits_nobody(self, combat: &CombatFacts) -> bool {
        match self {
            Self::Any => false,
            Self::AngryAt => combat.angry_at == AngryAt::Nobody,
        }
    }

    fn admits(self, combat: &CombatFacts, candidate: &Candidate) -> bool {
        match self {
            Self::Any => true,
            Self::AngryAt => match combat.angry_at {
                AngryAt::Nobody => false,
                AngryAt::One(key) => candidate.key == key,
                AngryAt::AnyPlayer => candidate.kind == EntityType::Player,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Keep {
    Unseen(Sight),
    WhileAttackableAndSeen,
}

impl NearestTarget {
    #[must_use]
    pub fn new(
        types: &'static [EntityType],
        condition: TargetCondition,
        interval: u32,
        keep: Keep,
        gate: Part,
    ) -> Self {
        Self {
            types,
            condition,
            interval,
            keep,
            gate,
            base: TargetGoal::default(),
            found: None,
            accepted: false,
        }
    }

    pub fn can_start<W, P>(&mut self, turn: &Turn<'_, W, P>, scratch: &mut AiScratch) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.found = self.find(turn, scratch);
        self.found.is_some()
    }

    fn find<W, P>(&self, turn: &Turn<'_, W, P>, scratch: &mut AiScratch) -> Option<EntityUuid>
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        if self.condition.admits_nobody(&turn.combat) {
            return None;
        }
        if self.interval > 0
            && turn
                .random(self.gate)
                .below(self.interval / 2 + self.interval % 2)
                != 0
        {
            return None;
        }
        if self.condition == TargetCondition::AngryAt
            && let AngryAt::One(key) = turn.combat.angry_at
            && self.types.iter().all(|&kind| kind == EntityType::Player)
        {
            return turn
                .world
                .candidate(key)
                .filter(|candidate| {
                    self.types.contains(&candidate.kind)
                        && self.attackable(turn, candidate)
                        && sees(turn, candidate)
                })
                .map(|candidate| candidate.key);
        }
        let seeker = Seeker {
            key: turn.view.key,
            position: turn.view.position,
            eye: turn.view.eye(),
            bounds: turn.combat.bounds,
            difficulty: turn.combat.difficulty,
            range: turn.combat.follow_range,
        };
        nearest_target(
            turn.world,
            &seeker,
            self.types,
            |candidate| self.condition.admits(&turn.combat, candidate),
            scratch,
        )
    }

    fn attackable<W: ?Sized, P: ?Sized>(
        &self,
        turn: &Turn<'_, W, P>,
        candidate: &Candidate,
    ) -> bool {
        self.condition.admits(&turn.combat, candidate)
            && passes_combat_test(turn, candidate, Some(turn.combat.follow_range))
    }

    pub fn start(&mut self, intents: &mut Intents) {
        if let Some(found) = self.found.take() {
            self.accepted = false;
            self.base.start(found, TargetGoalKind::Nearest, intents);
        }
    }

    pub(crate) fn can_continue<W, P>(&mut self, turn: &Turn<'_, W, P>) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        match self.keep {
            Keep::Unseen(sight) => self.base.can_continue(turn, sight, UNSEEN_LIMIT),
            Keep::WhileAttackableAndSeen => {
                self.accepted |= self.base.holds(turn);
                self.accepted
                    && self
                        .base
                        .target()
                        .and_then(|key| turn.world.candidate(key))
                        .is_some_and(|target| self.attackable(turn, &target) && sees(turn, &target))
            }
        }
    }

    pub(crate) fn stop<W: ?Sized, P: ?Sized>(
        &mut self,
        turn: &Turn<'_, W, P>,
        intents: &mut Intents,
    ) {
        self.base.stop(turn, TargetGoalKind::Nearest, intents);
    }
}
