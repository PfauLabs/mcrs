use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::Messages;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_debug_value::DebugChange;
use mcrs_minecraft_debug_value::DebugType;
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
    let mut waiting = Vec::new();
    for value in values.drain() {
        let Ok((id, published)) = entities.get(value.entity) else {
            continue;
        };
        let Some(tile) = published.tile() else {
            waiting.retain(|held: &SetDebugValue| {
                held.entity != value.entity || !replaces(&value.change, &held.change)
            });
            waiting.push(value);
            continue;
        };
        events.push(
            tile,
            id.0,
            EntityEvent::Data(MobReport::Debug(value.change).into()),
        );
    }
    values.write_batch(waiting);
}

fn replaces(new: &DebugChange, old: &DebugChange) -> bool {
    match new {
        DebugChange::Update(update) => update.kind() == kind_of(old),
        DebugChange::Countdown(_) => matches!(old, DebugChange::Countdown(_)),
    }
}

fn kind_of(change: &DebugChange) -> DebugType {
    match change {
        DebugChange::Update(update) => update.kind(),
        DebugChange::Countdown(_) => DebugType::EntityPaths,
    }
}
