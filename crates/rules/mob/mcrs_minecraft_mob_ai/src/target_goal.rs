use crate::GoalWorld;
use crate::TargetCandidates;
use crate::Turn;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_goals::TakenTarget;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::TargetGoalKind;
use mcrs_minecraft_mob_view::TargetIntent;

use crate::combat_test::is_valid_target;
use crate::combat_test::sees;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sight {
    Required,
    Ignored,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct TargetGoal {
    unseen: u32,
    taken: TakenTarget,
}

impl TargetGoal {
    pub(crate) const fn target(&self) -> Option<EntityUuid> {
        self.taken.get()
    }

    pub(crate) fn start(
        &mut self,
        target: EntityUuid,
        goal: TargetGoalKind,
        intents: &mut Intents,
    ) {
        self.unseen = 0;
        self.taken.start(target);
        intents.target = Some(TargetIntent {
            target: Some(target),
            goal,
        });
    }

    pub(crate) fn holds<W: ?Sized, P: ?Sized>(&self, turn: &Turn<'_, W, P>) -> bool {
        self.taken.holds(turn.combat.attack_target)
    }

    pub(crate) fn can_continue<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        sight: Sight,
        unseen_limit: u32,
    ) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        if !self.holds(turn) {
            return false;
        }
        let Some(target) = self.target().and_then(|key| turn.world.candidate(key)) else {
            return false;
        };
        let reach = turn.combat.follow_range;
        if !is_valid_target(turn.combat.difficulty, &target)
            || target.position.distance_squared(turn.view.position) > reach * reach
        {
            return false;
        }
        if sight == Sight::Ignored {
            return true;
        }
        if sees(turn, &target) {
            self.unseen = 0;
            return true;
        }
        self.unseen = self.unseen.saturating_add(1);
        self.unseen <= unseen_limit
    }

    pub(crate) fn stop<W: ?Sized, P: ?Sized>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goal: TargetGoalKind,
        intents: &mut Intents,
    ) {
        if self.holds(turn) {
            intents.target = Some(TargetIntent { target: None, goal });
        }
        self.taken.stop();
    }
}
