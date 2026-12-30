use bevy::math::DVec3;
use bevy::prelude::*;

use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_entity_visual::Motion;
use mcrs_minecraft_motion_state::{
    FallDistance, Rotation, Transform as PhysicsTransform, Velocity,
};

use crate::local_player::{LastSentMovement, Sprint};
use mcrs_minecraft_client_session::LocalPlayer;

pub fn player_at(position: DVec3, yaw: f32, pitch: f32) -> impl Bundle {
    let physics =
        PhysicsTransform::from_translation(position).with_rotation(Rotation::new(yaw, pitch));
    (
        LocalPlayer,
        physics,
        Motion::new(physics, DVec3::ZERO),
        FallDistance::default(),
        Velocity(DVec3::ZERO),
        Sprint::default(),
        LastSentMovement::default(),
        Selected::default(),
    )
}
