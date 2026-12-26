use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::Messages;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_debug_value::DebugChange;
use mcrs_minecraft_engine_entity_motion_replication::PublishedTile;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_replication::MobReport;

#[derive(Message, Clone, Debug, PartialEq)]
pub struct SetDebugValue {
    pub entity: Entity,
    pub change: DebugChange,
}

pub(crate) fn publish_values(
    mut values: ResMut<Messages<SetDebugValue>>,
    entities: Query<(&MotionId, &PublishedTile)>,
    mut events: ResMut<TileEvents>,
) {
    for SetDebugValue { entity, change } in values.drain() {
        if let Ok((id, published)) = entities.get(entity)
            && let Some(tile) = published.tile()
        {
            events.push(
                tile,
                id.0,
                EntityEvent::Data(MobReport::Debug(change).into()),
            );
        }
    }
}
