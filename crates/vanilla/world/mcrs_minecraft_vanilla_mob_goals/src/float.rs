use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::MobView;
use mcrs_minecraft_motion_state::fluid_jump_threshold;

use crate::goal_names;
use crate::parts::FLOAT_JUMP;

const JUMP_CHANCE: f64 = 0.8;

#[must_use]
pub const fn float_goal(priority: u8) -> KeyedGoal {
    KeyedGoal::new(
        goal_names::FLOAT,
        GoalList::Action,
        priority,
        ControlFlags::JUMP,
    )
    .every_tick()
}

#[must_use]
pub fn should_float(view: &MobView) -> bool {
    let deep_water = view.flags.contains(MobFlags::IN_FLOATABLE_WATER)
        && view.fluid.water_height > fluid_jump_threshold(view.eye_height);
    deep_water || view.fluid.in_lava()
}

pub fn float_tick<W: ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>, intents: &mut Intents) {
    intents.jump |= turn.random(FLOAT_JUMP).chance(JUMP_CHANCE);
}
