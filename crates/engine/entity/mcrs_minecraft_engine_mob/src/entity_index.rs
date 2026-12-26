use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_entity_key::EntityUuid;
use rustc_hash::FxHashMap;

#[derive(Resource, Debug, Default)]
pub struct EntityIndex(FxHashMap<EntityUuid, Entity>);

impl EntityIndex {
    #[must_use]
    pub fn get(&self, uuid: EntityUuid) -> Option<Entity> {
        self.0.get(&uuid).copied()
    }
}

pub(crate) fn index_entity(
    add: On<Add<EntityUuid>>,
    uuids: Query<&EntityUuid>,
    index: Option<ResMut<EntityIndex>>,
) {
    let entity = add.event().entity;
    if let (Some(mut index), Ok(&uuid)) = (index, uuids.get(entity)) {
        index.0.insert(uuid, entity);
    }
}

pub(crate) fn forget_entity(
    remove: On<Remove<EntityUuid>>,
    uuids: Query<&EntityUuid>,
    index: Option<ResMut<EntityIndex>>,
) {
    let entity = remove.event().entity;
    if let (Some(mut index), Ok(&uuid)) = (index, uuids.get(entity))
        && index.get(uuid) == Some(entity)
    {
        index.0.remove(&uuid);
    }
}
