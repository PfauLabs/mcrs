use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_slots::SlotRef;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerHolders {
    pub cursor: Entity,
    pub craft_grid: Entity,
    pub craft_result: Entity,
}

impl PlayerHolders {
    #[must_use]
    pub fn cursor_slot(&self) -> SlotRef {
        SlotRef {
            holder: self.cursor,
            index: 0,
        }
    }
}
