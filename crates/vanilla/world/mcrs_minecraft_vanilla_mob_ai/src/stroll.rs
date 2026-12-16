use glam::DVec3;
use mcrs_minecraft_goals::KeyedRandom;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::MobFlags;

use crate::STROLL_SEARCH;
use crate::STROLL_WAIT;
use crate::SearchRange;
use crate::random_position;

pub const STROLL_CHANCE: f64 = 1.0 / 60.0;

pub const STROLL_IDLE_LIMIT: u32 = 100;

pub const IDLE_RESET_RANGE: f64 = 32.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StrollGoal;

impl StrollGoal {
    #[must_use]
    pub fn is_eligible<W: ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>) -> bool {
        let view = turn.view;
        !view.flags.contains(MobFlags::CONTROLLED) && view.idle_time < STROLL_IDLE_LIMIT
    }

    pub fn start_destination<W: GoalWorld + ?Sized, P: ?Sized>(
        turn: &Turn<'_, W, P>,
    ) -> Option<DVec3> {
        if !Self::is_eligible(turn)
            || !KeyedRandom::of_turn(turn, STROLL_WAIT).chance(STROLL_CHANCE)
        {
            return None;
        }
        stroll_destination(turn)
    }

    #[must_use]
    pub fn can_continue<W: ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>, path_running: bool) -> bool {
        path_running && !turn.view.flags.contains(MobFlags::CONTROLLED)
    }
}

fn stroll_destination<W: GoalWorld + ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>) -> Option<DVec3> {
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
