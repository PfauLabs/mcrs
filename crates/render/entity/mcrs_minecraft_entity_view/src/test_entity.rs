use bevy::prelude::Bundle;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::ShownHealth;
use mcrs_minecraft_entity_visual::{ClientEntity, Equipment, Living, Motion, Placement};
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_pose::Pose;

pub(crate) fn living_entity(kind: EntityType) -> impl Bundle {
    let placement = Placement::default();
    (
        ClientEntity {
            network_id: i32::MIN,
            uuid: <_>::default(),
        },
        kind,
        Motion::new(placement, placement.position),
        Age::new(0),
        Pose::default(),
        ShownHealth::default(),
        Living::new(placement.look.yaw),
        Equipment::default(),
    )
}
