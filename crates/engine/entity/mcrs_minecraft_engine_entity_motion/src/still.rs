use bevy_ecs::bundle::Bundle;
use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::OrientationState;

use crate::Contacts;
use crate::entity_motion::{OrientationComponents, orientation_components};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Still;

#[must_use]
pub fn still_entity(
    uuid: EntityUuid,
    position: DVec3,
    orientation: OrientationState,
) -> impl Bundle {
    let OrientationComponents {
        look: rotation,
        body: body_rotation,
    } = orientation_components(&orientation);
    let transform = Transform {
        translation: position,
        rotation,
    };
    (transform, body_rotation, Contacts::default(), uuid, Still)
}
