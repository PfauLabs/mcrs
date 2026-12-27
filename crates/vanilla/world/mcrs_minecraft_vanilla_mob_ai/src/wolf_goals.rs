use glam::DVec3;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::AngerDuration;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::HurtAlert;
use mcrs_minecraft_mob_ai::HurtByTarget;
use mcrs_minecraft_mob_ai::Keep;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::NearestTarget;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Sight;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::TargetScratch;
use mcrs_minecraft_mob_ai::TargetSet;
use mcrs_minecraft_mob_ai::TargetSlot;
use mcrs_minecraft_mob_ai::Temperament;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;

use crate::goal_names;
use crate::idle_goals::IdleGoal;
use crate::idle_goals::IdleGoals;
use crate::parts::ANGRY_PLAYER_WAIT;
use crate::parts::PREY_WAIT;
use crate::parts::SKELETON_WAIT;
use crate::stroll::IDLE_RESET_RANGE;

const WOLF_GOALS: [KeyedGoal; 7] = [
    KeyedGoal::new(
        goal_names::HURT_BY_TARGET,
        GoalList::Target,
        3,
        ControlFlags::TARGET,
    ),
    KeyedGoal::new(
        goal_names::ANGRY_PLAYER_TARGET,
        GoalList::Target,
        4,
        ControlFlags::TARGET,
    ),
    KeyedGoal::new(
        goal_names::PREY_TARGET,
        GoalList::Target,
        5,
        ControlFlags::TARGET,
    ),
    KeyedGoal::new(
        goal_names::SKELETON_TARGET,
        GoalList::Target,
        7,
        ControlFlags::TARGET,
    ),
    KeyedGoal::new(goal_names::STROLL, GoalList::Action, 8, ControlFlags::MOVE),
    KeyedGoal::new(
        goal_names::LOOK_AT_PLAYER,
        GoalList::Action,
        10,
        ControlFlags::LOOK,
    ),
    KeyedGoal::new(
        goal_names::LOOK_AROUND,
        GoalList::Action,
        10,
        ControlFlags::MOVE.union(ControlFlags::LOOK),
    ),
];

const TARGETS: usize = 4;

const LOOK_RANGE: f64 = 8.0;
const TARGET_INTERVAL: u32 = 10;
const ANGER: AngerDuration = AngerDuration {
    shortest: 400,
    longest: 780,
};

const PREY_TYPES: &[EntityType] = &[EntityType::Sheep, EntityType::Rabbit, EntityType::Fox];
const SKELETON_TYPES: &[EntityType] = &[
    EntityType::Skeleton,
    EntityType::Stray,
    EntityType::WitherSkeleton,
    EntityType::Bogged,
    EntityType::Parched,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WolfGoals {
    targets: [TargetSlot; TARGETS],
    idle: IdleGoals,
}

impl Default for WolfGoals {
    fn default() -> Self {
        let nearest = |targets, keep, gate| {
            TargetSlot::Nearest(NearestTarget::new(targets, TARGET_INTERVAL, keep, gate))
        };
        Self {
            targets: [
                TargetSlot::HurtBy(HurtByTarget::default(), HurtAlert::Others),
                nearest(
                    TargetSet::AngryPlayer,
                    Keep::Unseen(Sight::Required),
                    ANGRY_PLAYER_WAIT,
                ),
                nearest(TargetSet::Types(PREY_TYPES), Keep::Retest, PREY_WAIT),
                nearest(
                    TargetSet::Types(SKELETON_TYPES),
                    Keep::Unseen(Sight::Ignored),
                    SKELETON_WAIT,
                ),
            ],
            idle: IdleGoals::default(),
        }
    }
}

impl MobAi for WolfGoals {
    fn rules(&self) -> &'static AiRules {
        &AiRules {
            idle_reset_range: IDLE_RESET_RANGE,
        }
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        &WOLF_GOALS
    }

    fn temperament(&self) -> Temperament {
        Temperament::Neutral(ANGER)
    }

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        scratch: &mut TargetScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let mut mind = WolfTurn {
            turn,
            goals: self,
            intents,
            scratch,
            destination: None,
        };
        goals.evaluate(&mut mind, turn.view.disabled);
    }
}

struct WolfTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    goals: &'s mut WolfGoals,
    intents: &'s mut Intents,
    scratch: &'s mut TargetScratch,
    destination: Option<DVec3>,
}

impl<W, P> WolfTurn<'_, '_, '_, W, P>
where
    W: GoalWorld + TargetCandidates + ?Sized,
    P: PlayerRows + ?Sized,
{
    fn idle_goal(goal: usize) -> Option<IdleGoal> {
        goal.checked_sub(TARGETS).and_then(IdleGoal::at)
    }
}

impl<W, P> Goals for WolfTurn<'_, '_, '_, W, P>
where
    W: GoalWorld + TargetCandidates + ?Sized,
    P: PlayerRows + ?Sized,
{
    fn can_start(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        if let Some(slot) = self.goals.targets.get_mut(goal) {
            return slot.can_start(turn, self.scratch);
        }
        Self::idle_goal(goal).is_some_and(|idle| {
            self.goals
                .idle
                .can_start(idle, turn, LOOK_RANGE, &mut self.destination)
        })
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        if let Some(slot) = self.goals.targets.get_mut(goal) {
            return slot.can_continue(turn);
        }
        Self::idle_goal(goal)
            .is_some_and(|idle| self.goals.idle.can_continue(idle, turn, LOOK_RANGE))
    }

    fn start(&mut self, goal: usize) {
        let turn = self.turn;
        if let Some(slot) = self.goals.targets.get_mut(goal) {
            slot.start(turn, self.intents);
        } else if let Some(idle) = Self::idle_goal(goal) {
            self.goals
                .idle
                .start(idle, turn, &mut self.destination, self.intents);
        }
    }

    fn stop(&mut self, goal: usize) {
        let turn = self.turn;
        if let Some(slot) = self.goals.targets.get_mut(goal) {
            slot.stop(turn, self.intents);
        } else if let Some(idle) = Self::idle_goal(goal) {
            self.goals.idle.stop(idle, self.intents);
        }
    }

    fn tick(&mut self, goal: usize) {
        if let Some(idle) = Self::idle_goal(goal) {
            self.goals.idle.tick(idle, self.turn, self.intents);
        }
    }
}
