use glam::DVec3;
use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::TargetScratch;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_mob_view::Progress;

use crate::goal_names;
use crate::idle_goals::IdleGoal;
use crate::idle_goals::IdleGoals;
use crate::panic;
use crate::stroll::IDLE_RESET_RANGE;
use crate::stroll::walk_to;

const PIG_GOALS: [KeyedGoal; 4] = [
    KeyedGoal::new(goal_names::PANIC, GoalList::Action, 1, ControlFlags::MOVE),
    KeyedGoal::new(goal_names::STROLL, GoalList::Action, 6, ControlFlags::MOVE),
    KeyedGoal::new(
        goal_names::LOOK_AT_PLAYER,
        GoalList::Action,
        7,
        ControlFlags::LOOK,
    ),
    KeyedGoal::new(
        goal_names::LOOK_AROUND,
        GoalList::Action,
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
const IDLE: usize = 1;

const LOOK_RANGE: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FarmAnimalGoals {
    pub animal: FarmAnimal,
    idle: IdleGoals,
}

impl FarmAnimalGoals {
    #[must_use]
    pub fn new(animal: FarmAnimal) -> Self {
        Self {
            animal,
            idle: IdleGoals::default(),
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

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        _: &mut TargetScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let mut mind = PigTurn {
            animal: self.animal,
            turn,
            idle: &mut self.idle,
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
}

struct PigTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    idle: &'s mut IdleGoals,
    intents: &'s mut Intents,
    destination: Option<DVec3>,
    animal: FarmAnimal,
}

fn idle_goal(goal: usize) -> Option<IdleGoal> {
    goal.checked_sub(IDLE).and_then(IdleGoal::at)
}

impl<W: GoalWorld + ?Sized, P: PlayerRows + ?Sized> Goals for PigTurn<'_, '_, '_, W, P> {
    fn can_start(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        if goal == PANIC {
            self.destination = panic::panic_record_fresh(turn.view, turn.tick)
                .then(|| panic::panic_destination(turn))
                .flatten();
            return self.destination.is_some();
        }
        idle_goal(goal).is_some_and(|idle| {
            self.idle
                .can_start(idle, turn, LOOK_RANGE, &mut self.destination)
        })
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        if goal == PANIC {
            return turn.view.path == Progress::Running;
        }
        idle_goal(goal).is_some_and(|idle| self.idle.can_continue(idle, turn, LOOK_RANGE))
    }

    fn start(&mut self, goal: usize) {
        let turn = self.turn;
        if goal == PANIC {
            if let Some(destination) = self.destination.take() {
                walk_to(self.intents, destination, self.animal.panic_speed());
            }
        } else if let Some(idle) = idle_goal(goal) {
            self.idle
                .start(idle, turn, &mut self.destination, self.intents);
        }
    }

    fn stop(&mut self, goal: usize) {
        if let Some(idle) = idle_goal(goal) {
            self.idle.stop(idle, self.intents);
        }
    }

    fn tick(&mut self, goal: usize) {
        if let Some(idle) = idle_goal(goal) {
            self.idle.tick(idle, self.turn, self.intents);
        }
    }
}
