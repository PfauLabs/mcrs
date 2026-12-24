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
pub(crate) struct EntityIndex(FxHashMap<EntityUuid, Entity>);

impl EntityIndex {
    pub(crate) fn get(&self, key: EntityUuid) -> Option<Entity> {
        self.0.get(&key).copied()
    }
}

pub(crate) fn index_entity(
    add: On<Add<EntityUuid>>,
    keys: Query<&EntityUuid>,
    mut index: ResMut<EntityIndex>,
) {
    let entity = add.event().entity;
    if let Ok(&key) = keys.get(entity) {
        index.0.insert(key, entity);
    }
}

pub(crate) fn forget_entity(
    remove: On<Remove<EntityUuid>>,
    keys: Query<&EntityUuid>,
    mut index: ResMut<EntityIndex>,
) {
    let entity = remove.event().entity;
    if let Ok(&key) = keys.get(entity)
        && index.get(key) == Some(entity)
    {
        index.0.remove(&key);
    }
}
