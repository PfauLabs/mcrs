use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::Combat;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::HurtByTarget;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::NearestTarget;
use mcrs_minecraft_mob_ai::NoTargets;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Sight;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::TargetFilter;
use mcrs_minecraft_mob_ai::TargetGoal;
use mcrs_minecraft_mob_ai::TargetScratch;
use mcrs_minecraft_mob_ai::TargetSet;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_mob_view::TargetIntent;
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
const UNSEEN_LIMIT: u32 = 30;

const PREY_TYPES: &[EntityType] = &[EntityType::Sheep, EntityType::Rabbit, EntityType::Fox];
const SKELETON_TYPES: &[EntityType] = &[
    EntityType::Skeleton,
    EntityType::Stray,
    EntityType::WitherSkeleton,
    EntityType::Bogged,
    EntityType::Parched,
];

const ANGRY_PLAYER_TARGET: NearestTarget = NearestTarget {
    targets: TargetSet::Players,
    interval: TARGET_INTERVAL,
    filter: TargetFilter::AngryAt,
    sight: Sight::Required,
    gate: ANGRY_PLAYER_WAIT,
};
const PREY_TARGET: NearestTarget = NearestTarget {
    targets: TargetSet::Types(PREY_TYPES),
    interval: TARGET_INTERVAL,
    filter: TargetFilter::Any,
    sight: Sight::Required,
    gate: PREY_WAIT,
};
const SKELETON_TARGET: NearestTarget = NearestTarget {
    targets: TargetSet::Types(SKELETON_TYPES),
    interval: TARGET_INTERVAL,
    filter: TargetFilter::Any,
    sight: Sight::Ignored,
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

impl WolfGoals {
    fn run<W, P, C>(
        &mut self,
        turn: &Turn<'_, W, P>,
        targeting: Option<(&Combat<'_, C>, &mut TargetScratch)>,
        goals: &mut MobGoals,
        intents: &mut Intents,
    ) where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
        C: TargetCandidates + ?Sized,
    {
        let mut mind = WolfTurn {
            turn,
            targeting,
            goals: &mut self.goals,
            intents,
            destination: None,
            found: None,
        };
        goals.evaluate(&mut mind, turn.view.disabled);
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

    fn evaluate_combat<W, P, C>(
        &mut self,
        turn: &Turn<'_, W, P>,
        combat: &Combat<'_, C>,
        scratch: &mut TargetScratch,
        goals: &mut MobGoals,
        intents: &mut Intents,
    ) where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
        C: TargetCandidates + ?Sized,
    {
        self.run(turn, Some((combat, scratch)), goals, intents);
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.run(
            turn,
            None::<(&Combat<'_, NoTargets>, &mut TargetScratch)>,
            goals,
            intents,
        );
    }
}

struct WolfTurn<'s, 't, 'a, W: ?Sized, P: ?Sized, C: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    targeting: Option<(&'t Combat<'t, C>, &'s mut TargetScratch)>,
    goals: &'s mut GoalStates,
    intents: &'s mut Intents,
    destination: Option<DVec3>,
    found: Option<EntityUuid>,
}

impl<W, P, C> Goals for WolfTurn<'_, '_, '_, W, P, C>
where
    W: GoalWorld + ?Sized,
    P: PlayerRows + ?Sized,
    C: TargetCandidates + ?Sized,
{
    fn can_start(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        let nearest = match goal {
            HURT_BY => {
                return self
                    .targeting
                    .as_ref()
                    .is_some_and(|(combat, _)| self.goals.hurt_by.can_start(turn, combat));
            }
            ANGRY_PLAYER => &ANGRY_PLAYER_TARGET,
            PREY => &PREY_TARGET,
            SKELETON => &SKELETON_TARGET,
            STROLL => {
                self.destination = stroll_start_destination(turn);
                return self.destination.is_some();
            }
            LOOK_AT_PLAYER => return self.goals.look_at_player.can_start(turn, LOOK_RANGE),
            LOOK_AROUND => return LookAroundGoal::can_start(turn),
            _ => return false,
        };
        self.found = self
            .targeting
            .as_mut()
            .and_then(|(combat, scratch)| nearest.find(turn, combat, scratch));
        self.found.is_some()
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        let (state, sight) = match goal {
            HURT_BY => {
                return self.targeting.as_ref().is_some_and(|(combat, _)| {
                    self.goals.hurt_by.can_continue(turn, combat, self.intents)
                });
            }
            ANGRY_PLAYER => (&mut self.goals.angry_player, ANGRY_PLAYER_TARGET.sight),
            PREY => (&mut self.goals.prey, PREY_TARGET.sight),
            SKELETON => (&mut self.goals.skeleton, SKELETON_TARGET.sight),
            STROLL => return stroll_can_continue(turn, turn.view.path == Progress::Running),
            LOOK_AT_PLAYER => {
                return self.goals.look_at_player.can_continue(turn, LOOK_RANGE);
            }
            LOOK_AROUND => return self.goals.look_around.can_continue(turn),
            _ => return false,
        };
        self.targeting.as_ref().is_some_and(|(combat, _)| {
            state.can_continue(turn, combat, sight, UNSEEN_LIMIT, self.intents)
        })
    }

    fn start(&mut self, goal: usize) {
        let turn = self.turn;
        let state = match goal {
            HURT_BY => {
                if let Some((combat, _)) = &self.targeting {
                    self.goals.hurt_by.start(combat, self.intents);
                }
                return;
            }
            ANGRY_PLAYER => &mut self.goals.angry_player,
            PREY => &mut self.goals.prey,
            SKELETON => &mut self.goals.skeleton,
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
            self.intents.target = Some(TargetIntent::Set(target));
            state.start(None);
        }
    }

    fn stop(&mut self, goal: usize) {
        match goal {
            HURT_BY => self.goals.hurt_by.stop(self.intents),
            ANGRY_PLAYER => self.goals.angry_player.stop(self.intents),
            PREY => self.goals.prey.stop(self.intents),
            SKELETON => self.goals.skeleton.stop(self.intents),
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
