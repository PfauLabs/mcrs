use mcrs_minecraft_protocol_field::entity::MetaDataValue;

use crate::entry_value::entry_value;

entry_value!(InteractionWidth(f32) = 1.0 => MetaDataValue::Float);
entry_value!(InteractionHeight(f32) = 1.0 => MetaDataValue::Float);
entry_value!(InteractionResponse(bool) = false => MetaDataValue::Boolean);
