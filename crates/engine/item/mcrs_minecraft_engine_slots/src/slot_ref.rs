use bevy_ecs::entity::Entity;
use bevy_ecs::system::Query;

use crate::slots::Slots;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SlotRef {
    pub holder: Entity,
    pub index: u16,
}

impl SlotRef {
    #[must_use]
    pub fn stack(self, holders: &Query<&Slots>) -> Option<Entity> {
        holders.get(self.holder).ok()?.get(usize::from(self.index))
    }
}
