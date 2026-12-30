use bevy::prelude::*;
use mcrs_minecraft_entity_visual::Motion;
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;

use mcrs_minecraft_client_session::LocalPlayer;

pub fn capture_previous_position(
    player: Single<(&PhysicsTransform, &mut Motion), With<LocalPlayer>>,
) {
    let (transform, motion) = player.into_inner();
    motion
        .map_unchanged(|motion| &mut motion.previous)
        .set_if_neq(*transform);
}
