use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::system::Populated;
use bevy_ecs::world::Ref;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_visual::{Motion, MotionInterpolation, Placement};
use mcrs_minecraft_motion_state::Age;

use crate::Body;

pub(crate) fn step_orb_interpolations(mut orbs: Populated<(Ref<Age>, &mut Body, &mut Motion)>) {
    for (age, body, mut motion) in &mut orbs {
        if !ticked(&age) || !motion.interpolation.is_active() {
            continue;
        }
        let current = Placement {
            position: body.state().position,
            ..motion.current
        };
        let MotionInterpolation::Linear(linear) = &mut motion.interpolation else {
            continue;
        };
        let next = linear.step(current);
        motion.current = next;
        body.map_unchanged(|body| &mut body.step().position)
            .set_if_neq(next.position);
    }
}
