use bevy::math::DVec3;
use bevy::prelude::*;

use mcrs_minecraft_engine_entity::{Rotation, Transform as PhysicsTransform, Velocity};
use mcrs_minecraft_engine_slots::Selected;

use crate::local_player::{LastSentMovement, Sprint};
use crate::previous_position::PreviousPosition;
use mcrs_minecraft_client_session::Player;

pub fn player_at(position: DVec3, yaw: f32, pitch: f32) -> impl Bundle {
    let physics =
        PhysicsTransform::from_translation(position).with_rotation(Rotation::new(yaw, pitch));
    (
        Player,
        physics,
        PreviousPosition(position),
        Velocity(DVec3::ZERO),
        Sprint::default(),
        LastSentMovement::default(),
        Selected::default(),
    )
}
