use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_entity_key::EntityUuid;
use rustc_hash::FxHashMap;

use crate::mobs::Mob;

#[derive(Resource, Debug, Default)]
pub struct MobIndex(FxHashMap<EntityUuid, Entity>);

impl MobIndex {
    #[must_use]
    pub fn get(&self, uuid: EntityUuid) -> Option<Entity> {
        self.0.get(&uuid).copied()
    }

    pub fn claim(&mut self, uuid: EntityUuid, entity: Entity) -> bool {
        *self.0.entry(uuid).or_insert(entity) == entity
    }

    pub(crate) fn remove(&mut self, uuid: EntityUuid, entity: Entity) {
        if self.get(uuid) == Some(entity) {
            self.0.remove(&uuid);
        }
    }
}

pub(crate) fn index_mob(
    add: On<Add<Mob>>,
    mobs: Query<Option<&EntityUuid>, With<Mob>>,
    index: Option<ResMut<MobIndex>>,
) {
    let entity = add.event().entity;
    let Ok(key) = mobs.get(entity) else {
        return;
    };
    let Some(&key) = key else {
        tracing::warn!(%entity, "a mob has no UUID; it gets no network id");
        return;
    };
    if let Some(mut index) = index {
        index.claim(key, entity);
    }
}

pub(crate) fn forget_mob(
    remove: On<Remove<Mob>>,
    mobs: Query<&EntityUuid, With<Mob>>,
    index: Option<ResMut<MobIndex>>,
) {
    let entity = remove.event().entity;
    if let (Some(mut index), Ok(&key)) = (index, mobs.get(entity)) {
        index.remove(key, entity);
    }
}
