#![cfg(test)]
mod advance_tick_velocities;
mod entity_light;
mod sleeping_beds;

use bevy::prelude::*;
use glam::DVec3;
use mcrs_minecraft_client_column_cache::ColumnChange;
use mcrs_minecraft_client_entity_view::ClientEntityRenderPlugin;
use mcrs_minecraft_engine_entity_visual::CameraMode;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, Motion};
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;
use mcrs_minecraft_protocol::uuid::Uuid;

pub fn drawing_app() -> App {
    let mut app = App::new();
    app.init_resource::<Time<Fixed>>()
        .init_resource::<CameraMode>()
        .add_message::<ColumnChange>()
        .add_plugins(ClientEntityRenderPlugin);
    app
}

pub fn client_entity(kind: EntityType, position: DVec3) -> impl Bundle {
    let transform = PhysicsTransform::from_translation(position);
    (
        ClientEntity {
            network_id: 1,
            uuid: Uuid::from_u128(1),
        },
        kind,
        transform,
        Motion::new(transform, position),
    )
}
