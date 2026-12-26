use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_entity_key::EntityUuid;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::collections::hash_map::Entry;

#[derive(Resource, Debug, Default)]
pub struct EntityIndex(FxHashMap<EntityUuid, SmallVec<[Entity; 1]>>);

impl EntityIndex {
    #[must_use]
    pub fn get(&self, uuid: EntityUuid) -> Option<Entity> {
        self.0.get(&uuid)?.last().copied()
    }
}

pub(crate) fn index_entity(
    add: On<Add<EntityUuid>>,
    uuids: Query<&EntityUuid>,
    mut index: ResMut<EntityIndex>,
) {
    let entity = add.event().entity;
    if let Ok(&uuid) = uuids.get(entity) {
        index.0.entry(uuid).or_default().push(entity);
    }
}

pub(crate) fn forget_entity(
    remove: On<Remove<EntityUuid>>,
    uuids: Query<&EntityUuid>,
    mut index: ResMut<EntityIndex>,
) {
    let entity = remove.event().entity;
    if let Ok(&uuid) = uuids.get(entity)
        && let Entry::Occupied(mut holders) = index.0.entry(uuid)
    {
        holders.get_mut().retain(|holder| *holder != entity);
        if holders.get().is_empty() {
            holders.remove();
        }
    }
}
