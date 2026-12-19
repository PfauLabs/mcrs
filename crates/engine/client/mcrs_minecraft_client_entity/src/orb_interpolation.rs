use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_visual::{Motion, OrbTurn};
use mcrs_minecraft_motion_state::Age;

pub(crate) fn step_orb_turns(mut orbs: Populated<(Ref<Age>, &mut Motion, &mut OrbTurn)>) {
    for (age, mut motion, mut turn) in &mut orbs {
        if !ticked(&age) || !turn.is_active() {
            continue;
        }
        let next = turn.step(motion.current.rotation());
        if motion.current.rotation() != next {
            motion.current.yaw = next.yaw;
            motion.current.pitch = next.pitch;
        }
    }
}
