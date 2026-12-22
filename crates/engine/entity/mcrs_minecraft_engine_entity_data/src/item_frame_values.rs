use bevy_ecs::component::Component;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;

use crate::entry_value::{EntryValue, SpawnData, entry_value, var_int};

entry_value!(Front(Direction) = Direction::South => MetaDataValue::Direction);

impl SpawnData for Front {
    fn spawn_data(&self) -> i32 {
        self.0 as i32
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
pub struct ItemRotation(u8);

impl ItemRotation {
    pub const STEPS: u8 = 8;

    #[must_use]
    pub const fn new(steps: u8) -> Option<Self> {
        if steps < Self::STEPS {
            Some(Self(steps))
        } else {
            None
        }
    }
}

impl EntryValue for ItemRotation {
    fn entry(&self) -> MetaDataValue<'static> {
        var_int(i32::from(self.0))
    }
}
