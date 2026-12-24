use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::entity_data_index::{
    LIVING_FLAG_OFF_HAND, LIVING_FLAG_USING_ITEM,
};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveUse(Option<ItemInUse>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemInUse {
    pub hand: Hand,
    pub stack: Entity,
    pub start: u64,
}

impl ActiveUse {
    pub(crate) const fn new(item: ItemInUse) -> Self {
        Self(Some(item))
    }

    #[must_use]
    pub const fn get(&self) -> Option<ItemInUse> {
        self.0
    }

    pub const fn finish(&mut self) -> Option<ItemInUse> {
        self.0.take()
    }

    #[must_use]
    pub fn living_flags(&self) -> u8 {
        self.0.map_or(0, |item| match item.hand {
            Hand::Main => LIVING_FLAG_USING_ITEM,
            Hand::Off => LIVING_FLAG_USING_ITEM | LIVING_FLAG_OFF_HAND,
        })
    }
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemUseReleased {
    #[event_target]
    pub entity: Entity,
    pub hand: Hand,
    pub stack: Entity,
    pub ticks: u64,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemUseCancelled {
    #[event_target]
    pub entity: Entity,
    pub hand: Hand,
    pub stack: Entity,
    pub ticks: u64,
}
