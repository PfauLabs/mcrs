use glam::DVec3;
use mcrs_minecraft_goals::KeyedRandom;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::MobFlags;

use crate::STROLL_SEARCH;
use crate::STROLL_WAIT;
use crate::SearchRange;
use crate::random_position;
use mcrs_minecraft_goals::Gate;

pub const STROLL_CHANCE: f64 = 1.0 / 60.0;

pub const STROLL_IDLE_LIMIT: u32 = 100;

pub const IDLE_RESET_RANGE: f64 = 32.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StrollGoal {
    gate: Gate,
}

impl StrollGoal {
    #[must_use]
    pub fn is_eligible<W: ?Sized>(turn: &Turn<'_, W>, ticks: u64) -> bool {
        let view = turn.view;
        let idle = u64::from(view.idle_time).saturating_add(ticks);
        !view.flags.contains(MobFlags::CONTROLLED) && idle < u64::from(STROLL_IDLE_LIMIT)
    }

    pub fn start_destination<W: GoalWorld + ?Sized>(
        &mut self,
        turn: &Turn<'_, W>,
    ) -> Option<DVec3> {
        if !Self::is_eligible(turn, 0) {
            self.gate.end();
            return None;
        }
        if !self.gate.passes(turn, STROLL_WAIT, STROLL_CHANCE) {
            return None;
        }
        stroll_destination(turn)
    }

    #[must_use]
    pub fn can_continue<W: ?Sized>(turn: &Turn<'_, W>, path_running: bool) -> bool {
        path_running && !turn.view.flags.contains(MobFlags::CONTROLLED)
    }

    #[must_use]
    pub const fn gate(&self) -> Gate {
        self.gate
    }

    pub fn end_wait(&mut self) {
        self.gate.end();
    }
}

fn stroll_destination<W: GoalWorld + ?Sized>(turn: &Turn<'_, W>) -> Option<DVec3> {
    let mut random = KeyedRandom::of_turn(turn, STROLL_SEARCH);
    let world = turn.world;
    let feet = turn.view.position;
    if turn.view.flags.contains(MobFlags::IN_WATER) {
        return random_position::land_search(world, feet, SearchRange::new(15, 7), &mut random)
            .or_else(|| {
                random_position::default_search(world, feet, SearchRange::new(10, 7), &mut random)
            });
    }
    if random.chance(0.999) {
        random_position::land_search(world, feet, SearchRange::new(10, 7), &mut random)
    } else {
        random_position::default_search(world, feet, SearchRange::new(10, 7), &mut random)
    }
}
