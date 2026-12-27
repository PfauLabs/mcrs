use bevy_ecs::bundle::Bundle;
use bevy_ecs::component::Component;
use mcrs_minecraft_entity_kind::is_living;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    ClientEntity, Equipment, Living, Motion, Placement, SyncedData,
};
use mcrs_minecraft_motion_state::Age;
use uuid::Uuid;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostEntity;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraEntity;

const HOST_NETWORK_ID: i32 = i32::MIN;

pub const SNAP_DISTANCE: f64 = 64.0;

#[must_use]
pub fn host_living_entity(
    kind: EntityType,
    uuid: Uuid,
    placement: Placement,
) -> Option<impl Bundle> {
    if !is_living(kind) {
        return None;
    }
    let client = ClientEntity {
        network_id: HOST_NETWORK_ID,
        uuid,
        kind,
    };
    Some((
        HostEntity,
        client,
        Motion::new(placement, placement.position),
        Age::new(0),
        SyncedData::default(),
        Living::new(placement.yaw),
        Equipment::default(),
    ))
}
