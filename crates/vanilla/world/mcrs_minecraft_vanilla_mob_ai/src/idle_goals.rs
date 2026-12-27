use glam::DVec3;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::Progress;

use crate::look_around::LookAroundGoal;
use crate::look_at_player::LookAtPlayerGoal;
use crate::stroll::STROLL_SPEED;
use crate::stroll::stroll_can_continue;
use crate::stroll::stroll_start_destination;
use crate::stroll::walk_to;

#[derive(Clone, Copy, Debug)]
pub(crate) enum IdleGoal {
    Stroll,
    LookAtPlayer,
    LookAround,
}

impl IdleGoal {
    pub(crate) const fn at(offset: usize) -> Option<Self> {
        match offset {
            0 => Some(Self::Stroll),
            1 => Some(Self::LookAtPlayer),
            2 => Some(Self::LookAround),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct IdleGoals {
    look_at_player: LookAtPlayerGoal,
    look_around: LookAroundGoal,
}

impl IdleGoals {
    pub(crate) fn can_start<W, P>(
        &mut self,
        goal: IdleGoal,
        turn: &Turn<'_, W, P>,
        look_range: f64,
        destination: &mut Option<DVec3>,
    ) -> bool
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match goal {
            IdleGoal::Stroll => {
                *destination = stroll_start_destination(turn);
                destination.is_some()
            }
            IdleGoal::LookAtPlayer => self.look_at_player.can_start(turn, look_range),
            IdleGoal::LookAround => LookAroundGoal::can_start(turn),
        }
    }

    pub(crate) fn can_continue<W, P>(
        &mut self,
        goal: IdleGoal,
        turn: &Turn<'_, W, P>,
        look_range: f64,
    ) -> bool
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match goal {
            IdleGoal::Stroll => stroll_can_continue(turn, turn.view.path == Progress::Running),
            IdleGoal::LookAtPlayer => self.look_at_player.can_continue(turn, look_range),
            IdleGoal::LookAround => self.look_around.can_continue(turn),
        }
    }

    pub(crate) fn start<W, P>(
        &mut self,
        goal: IdleGoal,
        turn: &Turn<'_, W, P>,
        destination: &mut Option<DVec3>,
        intents: &mut Intents,
    ) where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match goal {
            IdleGoal::Stroll => {
                if let Some(destination) = destination.take() {
                    walk_to(intents, destination, STROLL_SPEED);
                }
            }
            IdleGoal::LookAtPlayer => self.look_at_player.start(turn),
            IdleGoal::LookAround => self.look_around.start(turn, intents),
        }
    }

    pub(crate) fn stop(&mut self, goal: IdleGoal, intents: &mut Intents) {
        match goal {
            IdleGoal::Stroll => intents.path = Some(PathIntent::Stop),
            IdleGoal::LookAtPlayer => self.look_at_player.stop(),
            IdleGoal::LookAround => self.look_around.stop(intents),
        }
    }

    pub(crate) fn tick<W, P>(
        &mut self,
        goal: IdleGoal,
        turn: &Turn<'_, W, P>,
        intents: &mut Intents,
    ) where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        if let IdleGoal::LookAtPlayer = goal {
            self.look_at_player.tick(turn, intents);
        }
    }
}
