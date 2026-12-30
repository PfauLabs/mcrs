use mcrs_minecraft_entity_value::{
    CustomName, Invisible, NameVisible, OnFire, PlayerSprinting, ShiftKey,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::{
    SHARED_FLAG_GLOWING, SHARED_FLAG_INVISIBLE, SHARED_FLAG_ON_FIRE, SHARED_FLAG_SHIFT,
    SHARED_FLAG_SPRINT,
};

use crate::entry_value::{BitsValue, EntryData, EntryValue, flag_value};

flag_value!(Glowing = SHARED_FLAG_GLOWING);

impl BitsValue for OnFire {
    fn bits(&self) -> u8 {
        if self.0 { SHARED_FLAG_ON_FIRE } else { 0 }
    }
}

impl BitsValue for Invisible {
    fn bits(&self) -> u8 {
        if self.0 { SHARED_FLAG_INVISIBLE } else { 0 }
    }
}

impl BitsValue for ShiftKey {
    fn bits(&self) -> u8 {
        if self.0 { SHARED_FLAG_SHIFT } else { 0 }
    }
}

impl BitsValue for PlayerSprinting {
    fn bits(&self) -> u8 {
        if self.0 { SHARED_FLAG_SPRINT } else { 0 }
    }
}

impl EntryValue for NameVisible {
    fn entry(&self) -> EntryData {
        EntryData::Value(MetaDataValue::Boolean(self.0))
    }
}

impl EntryValue for CustomName {
    fn entry(&self) -> EntryData {
        EntryData::OptionalText(self.0.clone())
    }
}
