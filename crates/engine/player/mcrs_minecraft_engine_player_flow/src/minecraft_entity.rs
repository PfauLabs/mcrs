use bevy_ecs::bundle::Bundle;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::Transform;

#[derive(Bundle)]
pub struct EntityBundle {
    pub dimension: InDimension,
    pub transform: Transform,
    pub uuid: EntityUuid,
}
