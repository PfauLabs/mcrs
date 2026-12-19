use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_entity_motion::{OrbPlacement, OrbTarget};
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_visual::Motion;
use mcrs_minecraft_motion_state::Age;

pub(crate) fn step_orb_interpolations(
    mut orbs: Populated<(Ref<Age>, &mut Motion, &mut MotionState, &mut OrbTarget)>,
) {
    for (age, mut motion, state, mut orb) in &mut orbs {
        if !ticked(&age) || !orb.is_active() {
            continue;
        }
        let current = OrbPlacement {
            position: state.0.body.position,
            yaw: motion.current.yaw,
            pitch: motion.current.pitch,
        };
        let next = orb.step(current);
        state
            .map_unchanged(|state| &mut state.0.body.position)
            .set_if_neq(next.position);
        if motion.current.yaw != next.yaw || motion.current.pitch != next.pitch {
            motion.current.yaw = next.yaw;
            motion.current.pitch = next.pitch;
        }
    }
}
