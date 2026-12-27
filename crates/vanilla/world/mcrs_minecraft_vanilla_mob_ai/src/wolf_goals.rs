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
use mcrs_minecraft_mob_ai::Temperament;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::Progress;

use crate::goal_names;
use crate::look_around::LookAroundGoal;
use crate::look_at_player::LookAtPlayerGoal;
use crate::parts::ANGRY_PLAYER_WAIT;
use crate::parts::PREY_WAIT;
use crate::parts::SKELETON_WAIT;
use crate::stroll::IDLE_RESET_RANGE;
use crate::stroll::STROLL_SPEED;
use crate::stroll::stroll_can_continue;
use crate::stroll::stroll_start_destination;
use crate::stroll::walk_to;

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

const HURT_BY: usize = 0;
const ANGRY_PLAYER: usize = 1;
const PREY: usize = 2;
const SKELETON: usize = 3;
const STROLL: usize = 4;
const LOOK_AT_PLAYER: usize = 5;
const LOOK_AROUND: usize = 6;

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WolfGoals {
    goals: GoalStates,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GoalStates {
    hurt_by: HurtByTarget,
    angry_player: NearestTarget,
    prey: NearestTarget,
    skeleton: NearestTarget,
    look_at_player: LookAtPlayerGoal,
    look_around: LookAroundGoal,
}

impl Default for GoalStates {
    fn default() -> Self {
        let nearest =
            |targets, keep, gate| NearestTarget::new(targets, TARGET_INTERVAL, keep, gate);
        Self {
            hurt_by: HurtByTarget::default(),
            angry_player: nearest(
                TargetSet::AngryPlayer,
                Keep::Unseen(Sight::Required),
                ANGRY_PLAYER_WAIT,
            ),
            prey: nearest(TargetSet::Types(PREY_TYPES), Keep::Retest, PREY_WAIT),
            skeleton: nearest(
                TargetSet::Types(SKELETON_TYPES),
                Keep::Unseen(Sight::Ignored),
                SKELETON_WAIT,
            ),
            look_at_player: LookAtPlayerGoal::default(),
            look_around: LookAroundGoal::default(),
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
            goals: &mut self.goals,
            intents,
            scratch,
            destination: None,
        };
        goals.evaluate(&mut mind, turn.view.disabled);
    }
}

struct WolfTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    goals: &'s mut GoalStates,
    intents: &'s mut Intents,
    scratch: &'s mut TargetScratch,
    destination: Option<DVec3>,
}

impl GoalStates {
    fn nearest(&mut self, goal: usize) -> Option<&mut NearestTarget> {
        match goal {
            ANGRY_PLAYER => Some(&mut self.angry_player),
            PREY => Some(&mut self.prey),
            SKELETON => Some(&mut self.skeleton),
            _ => None,
        }
    }
}

impl<W, P> Goals for WolfTurn<'_, '_, '_, W, P>
where
    W: GoalWorld + TargetCandidates + ?Sized,
    P: PlayerRows + ?Sized,
{
    fn can_start(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        match goal {
            HURT_BY => self.goals.hurt_by.can_start(turn),
            STROLL => {
                self.destination = stroll_start_destination(turn);
                self.destination.is_some()
            }
            LOOK_AT_PLAYER => self.goals.look_at_player.can_start(turn, LOOK_RANGE),
            LOOK_AROUND => LookAroundGoal::can_start(turn),
            _ => {
                let scratch = &mut *self.scratch;
                self.goals
                    .nearest(goal)
                    .is_some_and(|nearest| nearest.can_start(turn, scratch))
            }
        }
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        match goal {
            HURT_BY => self.goals.hurt_by.can_continue(turn),
            STROLL => stroll_can_continue(turn, turn.view.path == Progress::Running),
            LOOK_AT_PLAYER => self.goals.look_at_player.can_continue(turn, LOOK_RANGE),
            LOOK_AROUND => self.goals.look_around.can_continue(turn),
            _ => self
                .goals
                .nearest(goal)
                .is_some_and(|nearest| nearest.can_continue(turn)),
        }
    }

    fn start(&mut self, goal: usize) {
        let turn = self.turn;
        match goal {
            HURT_BY => self
                .goals
                .hurt_by
                .start(turn, HurtAlert::Others, self.intents),
            STROLL => {
                if let Some(destination) = self.destination.take() {
                    walk_to(self.intents, destination, STROLL_SPEED);
                }
            }
            LOOK_AT_PLAYER => self.goals.look_at_player.start(turn),
            LOOK_AROUND => self.goals.look_around.start(turn, self.intents),
            _ => {
                if let Some(nearest) = self.goals.nearest(goal) {
                    nearest.start(self.intents);
                }
            }
        }
    }

    fn stop(&mut self, goal: usize) {
        let turn = self.turn;
        match goal {
            HURT_BY => self.goals.hurt_by.stop(turn, self.intents),
            STROLL => self.intents.path = Some(PathIntent::Stop),
            LOOK_AT_PLAYER => self.goals.look_at_player.stop(),
            LOOK_AROUND => self.goals.look_around.stop(self.intents),
            _ => {
                if let Some(nearest) = self.goals.nearest(goal) {
                    nearest.stop(turn, self.intents);
                }
            }
        }
    }

    fn tick(&mut self, goal: usize) {
        if goal == LOOK_AT_PLAYER {
            self.goals.look_at_player.tick(self.turn, self.intents);
        }
    }
}
