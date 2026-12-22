use bevy_ecs::bundle::Bundle;
use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::{BodyState, OrientationState};

use crate::{Body, Orientation};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Still;

#[must_use]
pub fn still_body(uuid: EntityUuid, position: DVec3, orientation: OrientationState) -> impl Bundle {
    let body = BodyState {
        position,
        ..BodyState::default()
    };
    (Body::new(body), Orientation::new(orientation), uuid, Still)
}
