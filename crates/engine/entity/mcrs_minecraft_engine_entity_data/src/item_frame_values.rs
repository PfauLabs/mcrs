use bevy_ecs::component::Component;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;

use crate::entry_value::{EntryData, EntryValue, entry_value, var_int};

entry_value!(Front(Direction) = Direction::South => MetaDataValue::Direction);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
pub struct ItemRotation(u8);

impl ItemRotation {
    pub(crate) const STEPS: u8 = 8;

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
    fn entry(&self) -> EntryData {
        EntryData::Value(var_int(i32::from(self.0)))
    }
}
