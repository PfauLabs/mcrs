use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;

use crate::entry_value::{EntryData, EntryValue};

impl EntryValue for Anger {
    fn entry(&self) -> EntryData {
        let end_time = self
            .end_time
            .map_or(-1, |time| i64::try_from(time).unwrap_or(i64::MAX));
        EntryData::Value(MetaDataValue::VarLong(VarLong(end_time)))
    }
}
