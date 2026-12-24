use core::fmt::Debug;
use core::hash::Hash;
use core::marker::PhantomData;

use glam::DVec3;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_goals::GoalSpec;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::Selector;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PathCost;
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

use crate::IDLE_RESET_RANGE;
use crate::LookAroundGoal;
use crate::LookAtPlayerGoal;
use crate::panic;
use crate::stroll_can_continue;
use crate::stroll_start_destination;

pub const PIG_GOALS: [GoalSpec; 4] = [
    GoalSpec::new(1, ControlFlags::MOVE),
    GoalSpec::new(6, ControlFlags::MOVE),
    GoalSpec::new(7, ControlFlags::LOOK),
    GoalSpec::new(8, ControlFlags::MOVE.union(ControlFlags::LOOK)),
];

pub trait FarmAnimal: Clone + Copy + Debug + Default + PartialEq + Eq + Hash {
    const PANIC_SPEED: f32;
    const PATH_COSTS: &'static [PathCost] = &LAND_PATH_COSTS;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pig;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cow;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sheep;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Chicken;

impl FarmAnimal for Pig {
    const PANIC_SPEED: f32 = 1.25;
}

impl FarmAnimal for Cow {
    const PANIC_SPEED: f32 = 2.0;
}

impl FarmAnimal for Sheep {
    const PANIC_SPEED: f32 = 1.25;
}

impl FarmAnimal for Chicken {
    const PANIC_SPEED: f32 = 1.4;
    const PATH_COSTS: &'static [PathCost] = &CHICKEN_PATH_COSTS;
}

pub type PigGoals = FarmAnimalGoals<Pig>;
pub type CowGoals = FarmAnimalGoals<Cow>;
pub type SheepGoals = FarmAnimalGoals<Sheep>;
pub type ChickenGoals = FarmAnimalGoals<Chicken>;

const PANIC: usize = 0;
const STROLL: usize = 1;
const LOOK_AT_PLAYER: usize = 2;
const LOOK_AROUND: usize = 3;

const STROLL_SPEED: f32 = 1.0;
const LOOK_RANGE: f64 = 6.0;

const PATH_REACH: u32 = 1;

const FIRE: PathCost = PathCost {
    kind: PathType::Fire,
    malus: -1.0,
};
const NEAR_FIRE: PathCost = PathCost {
    kind: PathType::FireInNeighbor,
    malus: 16.0,
};
const LAND_PATH_COSTS: [PathCost; 2] = [FIRE, NEAR_FIRE];
const CHICKEN_PATH_COSTS: [PathCost; 3] = [
    FIRE,
    NEAR_FIRE,
    PathCost {
        kind: PathType::Water,
        malus: 0.0,
    },
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FarmAnimalGoals<A> {
    selector: Selector,
    goals: GoalStates,
    animal: PhantomData<A>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct GoalStates {
    look_at_player: LookAtPlayerGoal,
    look_around: LookAroundGoal,
}

impl<A: FarmAnimal> FarmAnimalGoals<A> {
    #[must_use]
    pub fn selector(&self) -> &Selector {
        &self.selector
    }
}

impl<A: FarmAnimal> MobAi for FarmAnimalGoals<A> {
    fn rules(&self) -> &AiRules {
        const {
            &AiRules {
                idle_reset_range: IDLE_RESET_RANGE,
                path_costs: std::borrow::Cow::Borrowed(A::PATH_COSTS),
            }
        }
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let mut goals = PigTurn::<A, W, P> {
            turn,
            goals: &mut self.goals,
            intents,
            destination: None,
            animal: PhantomData,
        };
        self.selector.evaluate(&mut goals, turn.view.disabled);
        intents.panic = Some(if self.selector.is_running(PANIC) {
            Panic::Panicking
        } else {
            Panic::Calm
        });
    }
}

struct PigTurn<'s, 't, 'a, A, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    goals: &'s mut GoalStates,
    intents: &'s mut Intents,
    destination: Option<DVec3>,
    animal: PhantomData<A>,
}

impl<A: FarmAnimal, W: GoalWorld + ?Sized, P: PlayerRows + ?Sized> Goals
    for PigTurn<'_, '_, '_, A, W, P>
{
    fn specs(&self) -> &[GoalSpec] {
        &PIG_GOALS
    }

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
                    A::PANIC_SPEED
                } else {
                    STROLL_SPEED
                };
                if let Some(destination) = self.destination.take() {
                    self.intents.path = Some(PathIntent::Navigate(PathOrder {
                        target: PathTarget::Block(BlockPos::from(destination)),
                        reach: PATH_REACH,
                        length: None,
                        speed_modifier: speed,
                    }));
                }
            }
            LOOK_AT_PLAYER => self.goals.look_at_player.start(turn),
            LOOK_AROUND => self.goals.look_around.start(turn, self.intents),
            _ => {}
        }
    }

    fn stop(&mut self, goal: usize) {
        match goal {
            STROLL => self.intents.path = Some(PathIntent::Clear),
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
