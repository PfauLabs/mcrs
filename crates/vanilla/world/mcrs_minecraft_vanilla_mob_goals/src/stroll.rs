use glam::DVec3;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_voxel::BlockPos;

use crate::parts::STROLL_SEARCH;
use crate::parts::STROLL_WAIT;
use crate::random_position;
use crate::random_position::SearchRange;
use crate::random_position::WalkValue;

const STROLL_CHANCE: f64 = 1.0 / 60.0;

const STROLL_IDLE_LIMIT: u32 = 100;

const NEAR: SearchRange = SearchRange::new(10, 7);
const FAR: SearchRange = SearchRange::new(15, 7);

pub fn walk_to(intents: &mut Intents, destination: impl Into<BlockPos>, speed: f32) {
    let mut order = PathOrder::to(PathTarget::Block(destination.into()));
    order.speed_modifier = speed;
    intents.path = Some(PathIntent::Go(order));
}

fn stroll_is_eligible<W: ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>) -> bool {
    let view = turn.view;
    !view.flags.contains(MobFlags::CONTROLLED) && view.idle_time < STROLL_IDLE_LIMIT
}

pub(crate) fn stroll_start_destination<W: GoalWorld + ?Sized, P: ?Sized>(
    turn: &Turn<'_, W, P>,
    walk: WalkValue,
) -> Option<DVec3> {
    if !stroll_is_drawn(turn) {
        return None;
    }
    stroll_destination(turn, walk)
}

pub(crate) fn plain_stroll_start_destination<W: GoalWorld + ?Sized, P: ?Sized>(
    turn: &Turn<'_, W, P>,
    walk: WalkValue,
) -> Option<DVec3> {
    if !stroll_is_drawn(turn) {
        return None;
    }
    let mut random = turn.random(STROLL_SEARCH);
    random_position::default_search(turn.world, turn.view.position, NEAR, walk, &mut random)
}

fn stroll_is_drawn<W: ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>) -> bool {
    stroll_is_eligible(turn) && turn.random(STROLL_WAIT).chance(STROLL_CHANCE)
}

#[must_use]
pub(crate) fn stroll_can_continue<W: ?Sized, P: ?Sized>(
    turn: &Turn<'_, W, P>,
    path_running: bool,
) -> bool {
    path_running && !turn.view.flags.contains(MobFlags::CONTROLLED)
}

fn stroll_destination<W: GoalWorld + ?Sized, P: ?Sized>(
    turn: &Turn<'_, W, P>,
    walk: WalkValue,
) -> Option<DVec3> {
    let mut random = turn.random(STROLL_SEARCH);
    let world = turn.world;
    let feet = turn.view.position;
    if turn.view.fluid.in_water() {
        return random_position::land_search(world, feet, FAR, walk, &mut random)
            .or_else(|| random_position::default_search(world, feet, NEAR, walk, &mut random));
    }
    if random.chance(0.999) {
        random_position::land_search(world, feet, NEAR, walk, &mut random)
    } else {
        random_position::default_search(world, feet, NEAR, walk, &mut random)
    }
}
