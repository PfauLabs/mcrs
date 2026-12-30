use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_visual::OrbTurn;
use mcrs_minecraft_motion_state::{Age, Transform};

pub(crate) fn step_orb_turns(mut orbs: Populated<(Ref<Age>, &mut Transform, &mut OrbTurn)>) {
    for (age, mut transform, mut turn) in &mut orbs {
        if !ticked(&age) || !turn.is_active() {
            continue;
        }
        let rotation = turn.step(transform.rotation);
        let turned = transform.with_rotation(rotation);
        transform.set_if_neq(turned);
    }
}
