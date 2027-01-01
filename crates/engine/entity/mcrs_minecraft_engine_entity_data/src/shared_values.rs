use mcrs_minecraft_entity_value::{CustomName, Invisible, NameVisible, PlayerSprinting, ShiftKey};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::{
    SHARED_FLAG_GLOWING, SHARED_FLAG_INVISIBLE, SHARED_FLAG_SHIFT, SHARED_FLAG_SPRINT,
};

use crate::entry_value::{EntryData, EntryValue, flag_bits, flag_value};

flag_value!(Glowing = SHARED_FLAG_GLOWING);

flag_bits!(Invisible = SHARED_FLAG_INVISIBLE);
flag_bits!(ShiftKey = SHARED_FLAG_SHIFT);
flag_bits!(PlayerSprinting = SHARED_FLAG_SPRINT);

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
