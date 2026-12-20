use mcrs_minecraft_item_shape::SHAPES_775;

use crate::entity_data::EntityDataTable;
use crate::entity_data::EntityDataValue;
use crate::entity_data::IdValue;
use crate::layout::BYTE;
use crate::layout::Layout;
use crate::layout::Layouts;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout::STRING;
use crate::layout::TEXT;
use crate::layout_776::LAYOUTS_776;
use crate::packet_names::PACKET_NAMES_775;

pub const LEVEL_PARTICLES_HEAD_775: usize = 46;

pub const ENTITY_DATA_775: EntityDataTable = EntityDataTable::new(&[
    EntityDataValue::Fixed(1),
    EntityDataValue::VarInt,
    EntityDataValue::VarLong,
    EntityDataValue::Fixed(4),
    EntityDataValue::String,
    EntityDataValue::Text,
    EntityDataValue::OptionalText,
    EntityDataValue::Id(IdValue::Stack),
    EntityDataValue::Bool,
    EntityDataValue::Fixed(12),
    EntityDataValue::Fixed(8),
    EntityDataValue::OptionalFixed(8),
    EntityDataValue::VarInt,
    EntityDataValue::OptionalFixed(16),
    EntityDataValue::Id(IdValue::BlockState),
    EntityDataValue::Id(IdValue::OptionalBlockState),
    EntityDataValue::Id(IdValue::Particle),
    EntityDataValue::Particles,
    EntityDataValue::VarInts(3),
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::OptionalGlobalPos,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::Fixed(12),
    EntityDataValue::Fixed(16),
    EntityDataValue::Id(IdValue::Profile),
    EntityDataValue::VarInt,
]);

const TEAM: Layout = Layout::Record(&[
    TEXT,
    BYTE,
    Layout::VarInt,
    Layout::VarInt,
    Layout::VarInt,
    TEXT,
    TEXT,
    Layout::Rest,
]);

pub const ENTITY_DATA_776: EntityDataTable = ENTITY_DATA_775;

pub static LAYOUTS_775: Layouts = Layouts {
    base: Some(&LAYOUTS_776),
    names: PACKET_NAMES_775,
    stacks: SHAPES_775,
    tables: &[PacketTable {
        key: "play/clientbound",
        packets: &[PacketLayout::new(
            "set_player_team",
            Layout::Record(&[
                STRING,
                Layout::Switch(&[TEAM, Layout::Rest, TEAM, Layout::Rest, Layout::Rest]),
            ]),
        )],
    }],
};
