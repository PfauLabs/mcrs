use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::Temperament;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_combat::HurtByTarget;
use mcrs_minecraft_mob_combat::Keep;
use mcrs_minecraft_mob_combat::NearestTarget;
use mcrs_minecraft_mob_combat::Sight;
use mcrs_minecraft_mob_combat::TargetFilter;
use mcrs_minecraft_mob_combat::TargetGoal;
use mcrs_minecraft_mob_combat::TargetSet;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_voxel::BlockPos;

use crate::goal_names;
use crate::look_around::LookAroundGoal;
use crate::look_at_player::LookAtPlayerGoal;
use crate::parts::ANGRY_PLAYER_WAIT;
use crate::parts::PREY_WAIT;
use crate::parts::SKELETON_WAIT;
use crate::stroll::IDLE_RESET_RANGE;
use crate::stroll::stroll_can_continue;
use crate::stroll::stroll_start_destination;

const WOLF_GOALS: [KeyedGoal; 7] = [
    KeyedGoal::new(goal_names::HURT_BY_TARGET, 3, ControlFlags::TARGET),
    KeyedGoal::new(goal_names::ANGRY_PLAYER_TARGET, 4, ControlFlags::TARGET),
    KeyedGoal::new(goal_names::PREY_TARGET, 5, ControlFlags::TARGET),
    KeyedGoal::new(goal_names::SKELETON_TARGET, 7, ControlFlags::TARGET),
    KeyedGoal::new(goal_names::STROLL, 8, ControlFlags::MOVE),
    KeyedGoal::new(goal_names::LOOK_AT_PLAYER, 10, ControlFlags::LOOK),
    KeyedGoal::new(
        goal_names::LOOK_AROUND,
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

const STROLL_SPEED: f32 = 1.0;
const LOOK_RANGE: f64 = 8.0;
const TARGET_INTERVAL: u32 = 10;

const PREY_TYPES: &[EntityType] = &[EntityType::Sheep, EntityType::Rabbit, EntityType::Fox];
const SKELETON_TYPES: &[EntityType] = &[
    EntityType::Skeleton,
    EntityType::Stray,
    EntityType::WitherSkeleton,
    EntityType::Bogged,
    EntityType::Parched,
];

const ANGRY_PLAYER_GOAL: NearestTarget = NearestTarget {
    targets: TargetSet::Players,
    interval: TARGET_INTERVAL,
    filter: TargetFilter::AngryAt,
    keep: Keep::Unseen(Sight::Required),
    gate: ANGRY_PLAYER_WAIT,
};
const PREY_GOAL: NearestTarget = NearestTarget {
    targets: TargetSet::Types(PREY_TYPES),
    interval: TARGET_INTERVAL,
    filter: TargetFilter::Any,
    keep: Keep::Retest,
    gate: PREY_WAIT,
};
const SKELETON_GOAL: NearestTarget = NearestTarget {
    targets: TargetSet::Types(SKELETON_TYPES),
    interval: TARGET_INTERVAL,
    filter: TargetFilter::Any,
    keep: Keep::Unseen(Sight::Ignored),
    gate: SKELETON_WAIT,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WolfGoals {
    goals: GoalStates,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct GoalStates {
    hurt_by: HurtByTarget,
    angry_player: TargetGoal,
    prey: TargetGoal,
    skeleton: TargetGoal,
    look_at_player: LookAtPlayerGoal,
    look_around: LookAroundGoal,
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
        Temperament::Neutral
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let mut mind = WolfTurn {
            turn,
            goals: &mut self.goals,
            intents,
            destination: None,
            found: None,
        };
        goals.evaluate(&mut mind, turn.view.disabled);
    }
}

struct WolfTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    goals: &'s mut GoalStates,
    intents: &'s mut Intents,
    destination: Option<DVec3>,
    found: Option<EntityUuid>,
}

impl<W, P> Goals for WolfTurn<'_, '_, '_, W, P>
where
    W: GoalWorld + TargetCandidates + ?Sized,
    P: PlayerRows + ?Sized,
{
    fn can_start(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        let nearest = match goal {
            HURT_BY => return self.goals.hurt_by.can_start(turn),
            ANGRY_PLAYER => &ANGRY_PLAYER_GOAL,
            PREY => &PREY_GOAL,
            SKELETON => &SKELETON_GOAL,
            STROLL => {
                self.destination = stroll_start_destination(turn);
                return self.destination.is_some();
            }
            LOOK_AT_PLAYER => return self.goals.look_at_player.can_start(turn, LOOK_RANGE),
            LOOK_AROUND => return LookAroundGoal::can_start(turn),
            _ => return false,
        };
        self.found = nearest.find(turn);
        self.found.is_some()
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        let states = &mut *self.goals;
        match goal {
            HURT_BY => states.hurt_by.can_continue(turn),
            ANGRY_PLAYER => ANGRY_PLAYER_GOAL.can_continue(turn, &mut states.angry_player),
            PREY => PREY_GOAL.can_continue(turn, &mut states.prey),
            SKELETON => SKELETON_GOAL.can_continue(turn, &mut states.skeleton),
            STROLL => stroll_can_continue(turn, turn.view.path == Progress::Running),
            LOOK_AT_PLAYER => states.look_at_player.can_continue(turn, LOOK_RANGE),
            LOOK_AROUND => states.look_around.can_continue(turn),
            _ => false,
        }
    }

    fn start(&mut self, goal: usize) {
        let turn = self.turn;
        let (nearest, state) = match goal {
            HURT_BY => return self.goals.hurt_by.start(turn, self.intents),
            ANGRY_PLAYER => (&ANGRY_PLAYER_GOAL, &mut self.goals.angry_player),
            PREY => (&PREY_GOAL, &mut self.goals.prey),
            SKELETON => (&SKELETON_GOAL, &mut self.goals.skeleton),
            STROLL => {
                if let Some(destination) = self.destination.take() {
                    let target = PathTarget::Block(BlockPos::from(destination));
                    let mut order = PathOrder::to(target);
                    order.speed_modifier = STROLL_SPEED;
                    self.intents.path = Some(PathIntent::Go(order));
                }
                return;
            }
            LOOK_AT_PLAYER => return self.goals.look_at_player.start(turn),
            LOOK_AROUND => return self.goals.look_around.start(turn, self.intents),
            _ => return,
        };
        if let Some(target) = self.found.take() {
            nearest.start(state, target, self.intents);
        }
    }

    fn stop(&mut self, goal: usize) {
        let turn = self.turn;
        match goal {
            HURT_BY => self.goals.hurt_by.stop(turn, self.intents),
            ANGRY_PLAYER => self.goals.angry_player.stop(turn, self.intents),
            PREY => self.goals.prey.stop(turn, self.intents),
            SKELETON => self.goals.skeleton.stop(turn, self.intents),
            STROLL => self.intents.path = Some(PathIntent::Stop),
            LOOK_AT_PLAYER => self.goals.look_at_player.stop(),
            LOOK_AROUND => self.goals.look_around.stop(self.intents),
            _ => {}
        }
    }

    fn tick(&mut self, goal: usize) {
        if goal == LOOK_AT_PLAYER {
            self.goals.look_at_player.tick(self.turn, self.intents);
        }
    }
}
