use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;

use mcrs_minecraft_client_session::LocalPlayer;

#[derive(Copy, Clone, Debug, PartialEq, Component, Deref)]
pub struct PreviousPosition(pub(crate) DVec3);

impl PreviousPosition {
    #[must_use]
    pub fn new(position: DVec3) -> Self {
        Self(position)
    }
}

pub fn capture_previous_position(
    player: Single<(&PhysicsTransform, &mut PreviousPosition), With<LocalPlayer>>,
) {
    let (transform, mut previous) = player.into_inner();
    previous.set_if_neq(PreviousPosition(transform.translation));
}
