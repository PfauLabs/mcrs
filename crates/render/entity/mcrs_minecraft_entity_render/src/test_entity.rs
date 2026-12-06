use bevy::prelude::Bundle;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    Age, ClientEntity, Equipment, Living, Motion, Placement, SyncedData,
};

pub(crate) fn living_entity(kind: EntityType) -> impl Bundle {
    let placement = Placement::default();
    (
        ClientEntity {
            network_id: i32::MIN,
            uuid: <_>::default(),
            kind,
        },
        Motion::new(placement, placement.position),
        Age::default(),
        SyncedData::default(),
        Living::new(placement.yaw),
        Equipment::default(),
    )
}
