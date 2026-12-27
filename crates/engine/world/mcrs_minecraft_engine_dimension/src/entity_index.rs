use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Discard, Insert};
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Query, ResMut};
use bevy_ecs::world::{FromWorld, World};
use mcrs_minecraft_entity_key::EntityUuid;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

#[derive(Resource, Debug)]
pub struct EntityIndex(FxHashMap<EntityUuid, SmallVec<[Entity; 1]>>);

impl FromWorld for EntityIndex {
    fn from_world(world: &mut World) -> Self {
        world.add_observer(index_entity);
        world.add_observer(forget_entity);
        Self(FxHashMap::default())
    }
}

impl EntityIndex {
    #[must_use]
    pub fn get(&self, uuid: EntityUuid) -> Option<Entity> {
        self.0.get(&uuid)?.first().copied()
    }
}

fn index_entity(
    insert: On<Insert<EntityUuid>>,
    uuids: Query<&EntityUuid>,
    mut index: ResMut<EntityIndex>,
) {
    if let Ok(&uuid) = uuids.get(insert.entity) {
        index.0.entry(uuid).or_default().push(insert.entity);
    }
}

fn forget_entity(
    discard: On<Discard<EntityUuid>>,
    uuids: Query<&EntityUuid>,
    mut index: ResMut<EntityIndex>,
) {
    let Ok(&uuid) = uuids.get(discard.entity) else {
        return;
    };
    let Some(holders) = index.0.get_mut(&uuid) else {
        return;
    };
    holders.retain(|holder| *holder != discard.entity);
    if holders.is_empty() {
        index.0.remove(&uuid);
    }
}
