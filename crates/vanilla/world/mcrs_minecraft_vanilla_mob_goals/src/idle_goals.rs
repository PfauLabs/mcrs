use mcrs_minecraft_goals::GoalKey;
use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::Progress;
use mcrs_voxel::BlockPos;

use crate::goal_names;
use crate::look_around::LookAroundGoal;
use crate::look_at_player::LookAtPlayerGoal;
use crate::random_position::WalkValue;
use crate::stroll::stroll_can_continue;
use crate::stroll::stroll_start_destination;
use crate::stroll::walk_to;

pub const IDLE_RULES: AiRules = AiRules {
    idle_reset_range: 32.0,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdleSettings {
    pub look_range: f64,
    pub stroll_speed: f32,
    pub walk: WalkValue,
}

#[derive(Clone, Copy, Debug)]
pub enum IdleGoal {
    Stroll,
    LookAtPlayer,
    LookAround,
}

impl IdleGoal {
    #[must_use]
    pub const fn keyed(self, priority: u8) -> KeyedGoal {
        let (key, flags) = match self {
            Self::Stroll => (goal_names::STROLL, ControlFlags::MOVE),
            Self::LookAtPlayer => (goal_names::LOOK_AT_PLAYER, ControlFlags::LOOK),
            Self::LookAround => (
                goal_names::LOOK_AROUND,
                ControlFlags::MOVE.union(ControlFlags::LOOK),
            ),
        };
        KeyedGoal::new(key, GoalList::Action, priority, flags)
    }

    #[must_use]
    pub fn named(key: GoalKey) -> Option<Self> {
        [Self::Stroll, Self::LookAtPlayer, Self::LookAround]
            .into_iter()
            .find(|goal| goal.keyed(0).key == key)
    }

    #[must_use]
    pub const fn at(offset: usize) -> Option<Self> {
        match offset {
            0 => Some(Self::Stroll),
            1 => Some(Self::LookAtPlayer),
            2 => Some(Self::LookAround),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct IdleGoals {
    look_at_player: LookAtPlayerGoal,
    look_around: LookAroundGoal,
    destination: Option<BlockPos>,
}

impl IdleGoals {
    pub fn can_start<W, P>(
        &mut self,
        goal: IdleGoal,
        turn: &Turn<'_, W, P>,
        settings: IdleSettings,
    ) -> bool
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match goal {
            IdleGoal::Stroll => {
                self.destination =
                    stroll_start_destination(turn, settings.walk).map(BlockPos::from);
                self.destination.is_some()
            }
            IdleGoal::LookAtPlayer => self.look_at_player.can_start(turn, settings.look_range),
            IdleGoal::LookAround => LookAroundGoal::can_start(turn),
        }
    }

    pub fn can_continue<W, P>(
        &mut self,
        goal: IdleGoal,
        turn: &Turn<'_, W, P>,
        settings: IdleSettings,
    ) -> bool
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match goal {
            IdleGoal::Stroll => stroll_can_continue(turn, turn.view.path == Progress::Running),
            IdleGoal::LookAtPlayer => self.look_at_player.can_continue(turn, settings.look_range),
            IdleGoal::LookAround => self.look_around.can_continue(turn),
        }
    }

    pub fn start<W, P>(
        &mut self,
        goal: IdleGoal,
        turn: &Turn<'_, W, P>,
        intents: &mut Intents,
        settings: IdleSettings,
    ) where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match goal {
            IdleGoal::Stroll => {
                if let Some(destination) = self.destination.take() {
                    walk_to(intents, destination, settings.stroll_speed);
                }
            }
            IdleGoal::LookAtPlayer => self.look_at_player.start(turn),
            IdleGoal::LookAround => self.look_around.start(turn, intents),
        }
    }

    pub fn stop(&mut self, goal: IdleGoal, intents: &mut Intents) {
        match goal {
            IdleGoal::Stroll => intents.path = Some(PathIntent::Stop),
            IdleGoal::LookAtPlayer => self.look_at_player.stop(),
            IdleGoal::LookAround => self.look_around.stop(intents),
        }
    }

    pub fn tick<W, P>(&mut self, goal: IdleGoal, turn: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        if let IdleGoal::LookAtPlayer = goal {
            self.look_at_player.tick(turn, intents);
        }
    }
}
