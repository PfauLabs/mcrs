use bevy_ecs::lifecycle::Insert;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_dimension::EntityIdCounter;
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_item::Dropped;

pub(crate) fn assign_item_id(
    dropped: On<Insert<Dropped>>,
    mut ids: ResMut<EntityIdCounter>,
    network_ids: Res<NetworkIds>,
    mut commands: Commands,
) {
    let id = ids.allocate(|id| network_ids.is_live(id));
    commands
        .entity(dropped.event().entity)
        .try_insert(MotionId(id));
}
