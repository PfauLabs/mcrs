use mcrs_minecraft_protocol_field::entity_data_index::{MOB_FLAG_LEFT_HANDED, MOB_FLAG_NO_AI};

use crate::entry_value::flag_value;

flag_value!(NoAi = MOB_FLAG_NO_AI.cast_unsigned());
flag_value!(LeftHanded = MOB_FLAG_LEFT_HANDED.cast_unsigned());
