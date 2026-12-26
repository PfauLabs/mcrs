use bevy_ecs::bundle::Bundle;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Bundle)]
pub struct EntityBundle {
    pub dimension: InDimension,
    pub transform: Transform,
    pub uuid: EntityUuid,
}
