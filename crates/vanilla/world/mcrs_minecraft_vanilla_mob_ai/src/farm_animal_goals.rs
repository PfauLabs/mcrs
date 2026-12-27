use glam::DVec3;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_voxel::BlockPos;

use crate::float::float_jumps;
use crate::goal_names;
use crate::look_around::LookAroundGoal;
use crate::look_at_player::LookAtPlayerGoal;
use crate::panic;
use crate::stroll::IDLE_RESET_RANGE;
use crate::stroll::stroll_can_continue;
use crate::stroll::stroll_start_destination;

const PIG_GOALS: [KeyedGoal; 4] = [
    KeyedGoal::new(goal_names::PANIC, 1, ControlFlags::MOVE),
    KeyedGoal::new(goal_names::STROLL, 6, ControlFlags::MOVE),
    KeyedGoal::new(goal_names::LOOK_AT_PLAYER, 7, ControlFlags::LOOK),
    KeyedGoal::new(
        goal_names::LOOK_AROUND,
        8,
        ControlFlags::MOVE.union(ControlFlags::LOOK),
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FarmAnimal {
    Pig,
    Cow,
    Sheep,
    Chicken,
}

impl FarmAnimal {
    const fn panic_speed(self) -> f32 {
        match self {
            Self::Pig | Self::Sheep => 1.25,
            Self::Cow => 2.0,
            Self::Chicken => 1.4,
        }
    }
}

const PANIC: usize = 0;
const STROLL: usize = 1;
const LOOK_AT_PLAYER: usize = 2;
const LOOK_AROUND: usize = 3;

const STROLL_SPEED: f32 = 1.0;
const LOOK_RANGE: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FarmAnimalGoals {
    pub animal: FarmAnimal,
    goals: GoalStates,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct GoalStates {
    look_at_player: LookAtPlayerGoal,
    look_around: LookAroundGoal,
}

impl FarmAnimalGoals {
    #[must_use]
    pub fn new(animal: FarmAnimal) -> Self {
        Self {
            animal,
            goals: GoalStates::default(),
        }
    }
}

impl MobAi for FarmAnimalGoals {
    fn rules(&self) -> &'static AiRules {
        &AiRules {
            idle_reset_range: IDLE_RESET_RANGE,
        }
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        &PIG_GOALS
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let mut mind = PigTurn {
            animal: self.animal,
            turn,
            goals: &mut self.goals,
            intents,
            destination: None,
        };
        goals.evaluate(&mut mind, turn.view.disabled);
        intents.panic = Some(if goals.is_running(goal_names::PANIC) {
            Panic::Panicking
        } else {
            Panic::Calm
        });
    }

    fn holds_jump<W, P>(&self, turn: &Turn<'_, W, P>) -> bool
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        float_jumps(turn)
    }
}

struct PigTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    goals: &'s mut GoalStates,
    intents: &'s mut Intents,
    destination: Option<DVec3>,
    animal: FarmAnimal,
}

impl<W: GoalWorld + ?Sized, P: PlayerRows + ?Sized> Goals for PigTurn<'_, '_, '_, W, P> {
    fn can_start(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        self.destination = match goal {
            PANIC if panic::panic_record_fresh(turn.view, turn.tick) => {
                panic::panic_destination(turn)
            }
            STROLL => stroll_start_destination(turn),
            LOOK_AT_PLAYER => return self.goals.look_at_player.can_start(turn, LOOK_RANGE),
            LOOK_AROUND => return LookAroundGoal::can_start(turn),
            _ => None,
        };
        self.destination.is_some()
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        let path_running = turn.view.path == Progress::Running;
        match goal {
            PANIC => path_running,
            STROLL => stroll_can_continue(turn, path_running),
            LOOK_AT_PLAYER => self.goals.look_at_player.can_continue(turn, LOOK_RANGE),
            LOOK_AROUND => self.goals.look_around.can_continue(turn),
            _ => false,
        }
    }

    fn start(&mut self, goal: usize) {
        let turn = self.turn;
        match goal {
            PANIC | STROLL => {
                let speed = if goal == PANIC {
                    self.animal.panic_speed()
                } else {
                    STROLL_SPEED
                };
                if let Some(destination) = self.destination.take() {
                    let target = PathTarget::Block(BlockPos::from(destination));
                    let mut order = PathOrder::to(target);
                    order.speed_modifier = speed;
                    self.intents.path = Some(PathIntent::Go(order));
                }
            }
            LOOK_AT_PLAYER => self.goals.look_at_player.start(turn),
            LOOK_AROUND => self.goals.look_around.start(turn, self.intents),
            _ => {}
        }
    }

    fn stop(&mut self, goal: usize) {
        match goal {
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
