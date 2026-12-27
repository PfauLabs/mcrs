use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::TargetIntent;

use crate::Combat;
use crate::GoalWorld;
use crate::TargetCandidates;
use crate::Turn;
use crate::can_attack;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sight {
    Required,
    Ignored,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TargetGoal {
    unseen: u32,
    goal_target: Option<EntityUuid>,
}

impl TargetGoal {
    pub fn start(&mut self, goal_target: Option<EntityUuid>) {
        self.unseen = 0;
        self.goal_target = goal_target;
    }

    pub fn can_continue<W, P, C>(
        &mut self,
        turn: &Turn<'_, W, P>,
        combat: &Combat<'_, C>,
        sight: Sight,
        unseen_limit: u32,
        intents: &mut Intents,
    ) -> bool
    where
        W: GoalWorld + ?Sized,
        P: ?Sized,
        C: TargetCandidates + ?Sized,
    {
        let _ = (turn, sight, unseen_limit);
        current_target(combat, intents)
            .or(self.goal_target)
            .and_then(|key| combat.candidates.candidate(key))
            .is_some_and(|target| can_attack(combat.difficulty, &target))
    }

    pub fn stop(&mut self, intents: &mut Intents) {
        self.goal_target = None;
        intents.target = Some(TargetIntent::Clear);
    }
}

#[must_use]
pub fn current_target<C: ?Sized>(combat: &Combat<'_, C>, intents: &Intents) -> Option<EntityUuid> {
    intents
        .target
        .map_or(combat.attack_target, TargetIntent::target)
}
