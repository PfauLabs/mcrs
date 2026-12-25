use std::collections::BTreeMap;
use std::mem;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;

use mcrs_minecraft_engine_dimension::EntityIdRange;

#[derive(Resource, Debug)]
pub struct EntityIdRanges {
    next: u64,
    granted: BTreeMap<Entity, EntityIdRange>,
}

impl Default for EntityIdRanges {
    fn default() -> Self {
        Self {
            next: 2,
            granted: BTreeMap::new(),
        }
    }
}

impl EntityIdRanges {
    pub(crate) fn grant(&mut self) -> Option<EntityIdRange> {
        let range = EntityIdRange::starting_at(self.next)?;
        self.next = range.end();
        Some(range)
    }

    pub(crate) fn answer(&mut self, label: Entity) {
        if self.granted.contains_key(&label) {
            return;
        }
        let Some(range) = self.grant() else {
            tracing::error!(?label, "no global entity ids remain to grant");
            return;
        };
        self.granted.insert(label, range);
    }

    pub(crate) fn take_granted(&mut self) -> BTreeMap<Entity, EntityIdRange> {
        mem::take(&mut self.granted)
    }
}
