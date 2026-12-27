use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::MobView;

use crate::parts::FLOAT_JUMP;

const JUMP_CHANCE: f64 = 0.8;

pub(crate) fn float_jumps<W: ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>) -> bool {
    float_holds(turn.view) && turn.random(FLOAT_JUMP).chance(JUMP_CHANCE)
}

fn float_holds(view: &MobView) -> bool {
    view.water_height > view.jump_threshold || view.flags.contains(MobFlags::IN_LAVA)
}
