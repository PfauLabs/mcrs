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

const STROLL_CHANCE: f64 = 1.0 / 60.0;

const STROLL_IDLE_LIMIT: u32 = 100;

pub(crate) const STROLL_SPEED: f32 = 1.0;

pub(crate) const IDLE_RESET_RANGE: f64 = 32.0;

pub(crate) fn walk_to(intents: &mut Intents, destination: DVec3, speed: f32) {
    let mut order = PathOrder::to(PathTarget::Block(BlockPos::from(destination)));
    order.speed_modifier = speed;
    intents.path = Some(PathIntent::Go(order));
}

fn stroll_is_eligible<W: ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>) -> bool {
    let view = turn.view;
    !view.flags.contains(MobFlags::CONTROLLED) && view.idle_time < STROLL_IDLE_LIMIT
}

pub(crate) fn stroll_start_destination<W: GoalWorld + ?Sized, P: ?Sized>(
    turn: &Turn<'_, W, P>,
) -> Option<DVec3> {
    if !stroll_is_eligible(turn) || !turn.random(STROLL_WAIT).chance(STROLL_CHANCE) {
        return None;
    }
    stroll_destination(turn)
}

#[must_use]
pub(crate) fn stroll_can_continue<W: ?Sized, P: ?Sized>(
    turn: &Turn<'_, W, P>,
    path_running: bool,
) -> bool {
    path_running && !turn.view.flags.contains(MobFlags::CONTROLLED)
}

fn stroll_destination<W: GoalWorld + ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>) -> Option<DVec3> {
    let mut random = turn.random(STROLL_SEARCH);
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
