use crate::layout::ANGLE;
use crate::layout::BYTE;
use crate::layout::DirectBits;
use crate::layout::EMPTY;
use crate::layout::F32;
use crate::layout::F64;
use crate::layout::FlagWidth;
use crate::layout::I8;
use crate::layout::I16;
use crate::layout::I32;
use crate::layout::I64;
use crate::layout::IDENTIFIER;
use crate::layout::Layout;
use crate::layout::Layouts;
use crate::layout::LongCount;
use crate::layout::POSITION;
use crate::layout::PacketIndex;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout::Palette;
use crate::layout::STRING;
use crate::layout::TEXT;
use crate::layout::UUID;
use crate::layout::When;
use crate::layout_773::LAYOUTS_773;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_772;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_772;
use mcrs_minecraft_item_key::item_keys::ITEM_772;
use mcrs_minecraft_item_shape::SHAPES_772;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_772 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_field::ENTITY_DATA_772;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_772 as SERVERBOUND_NAMES;

const VEC3: Layout = Layout::Repeat(3, &F64);
const GLOBAL_POS: Layout = Layout::Record(&[IDENTIFIER, POSITION]);

const ENTITY_DATA: Layout = Layout::Terminated {
    end: 0xFF,
    item: &Layout::EntityData(ENTITY_DATA_772),
};

const SLOT_DISPLAY: Layout = Layout::Switch(&SLOT_DISPLAYS);

static SLOT_DISPLAYS: [Layout; 8] = [
    EMPTY,
    EMPTY,
    Layout::VarInt,
    Layout::Stack,
    IDENTIFIER,
    Layout::Record(&[
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Holder(&Layout::Undescribed("an inline trim pattern")),
    ]),
    Layout::Repeat(2, &Layout::Switch(&SLOT_DISPLAYS)),
    Layout::List(&Layout::Switch(&SLOT_DISPLAYS)),
];

const RECIPE_DISPLAY: Layout = Layout::Switch(&[
    Layout::Record(&[Layout::List(&SLOT_DISPLAY), SLOT_DISPLAY, SLOT_DISPLAY]),
    Layout::Record(&[
        Layout::VarInt,
        Layout::VarInt,
        Layout::List(&SLOT_DISPLAY),
        SLOT_DISPLAY,
        SLOT_DISPLAY,
    ]),
    Layout::Record(&[
        SLOT_DISPLAY,
        SLOT_DISPLAY,
        SLOT_DISPLAY,
        SLOT_DISPLAY,
        Layout::VarInt,
        F32,
    ]),
    Layout::Record(&[SLOT_DISPLAY, SLOT_DISPLAY, SLOT_DISPLAY]),
    Layout::Record(&[
        SLOT_DISPLAY,
        SLOT_DISPLAY,
        SLOT_DISPLAY,
        SLOT_DISPLAY,
        SLOT_DISPLAY,
    ]),
]);

const RECIPE_BOOK_ENTRY: Layout = Layout::Record(&[
    Layout::VarInt,
    RECIPE_DISPLAY,
    Layout::VarInt,
    Layout::VarInt,
    Layout::Optional(&Layout::List(&Layout::HolderSet)),
    BYTE,
]);

const ADVANCEMENT_DISPLAY: Layout = Layout::Record(&[
    TEXT,
    TEXT,
    Layout::Stack,
    Layout::VarInt,
    Layout::Flags {
        width: FlagWidth::Int,
        fields: &[When::set(0x01, IDENTIFIER)],
    },
    F32,
    F32,
]);

const ADVANCEMENT: Layout = Layout::Record(&[
    Layout::Optional(&IDENTIFIER),
    Layout::Optional(&ADVANCEMENT_DISPLAY),
    Layout::List(&Layout::List(&STRING)),
    Layout::Bool,
]);

const BOUNDS_F32: Layout = Layout::Flags {
    width: FlagWidth::Byte,
    fields: &[When::set(0x01, F32), When::set(0x02, F32)],
};
const BOUNDS_F64: Layout = Layout::Flags {
    width: FlagWidth::Byte,
    fields: &[When::set(0x01, F64), When::set(0x02, F64)],
};
const BOUNDS_I32: Layout = Layout::Flags {
    width: FlagWidth::Byte,
    fields: &[When::set(0x01, I32), When::set(0x02, I32)],
};
const BOUNDS_I64: Layout = Layout::Flags {
    width: FlagWidth::Byte,
    fields: &[When::set(0x01, I64), When::set(0x02, I64)],
};

const ARGUMENT_PROPERTIES: [Layout; 57] = [
    EMPTY,
    BOUNDS_F32,
    BOUNDS_F64,
    BOUNDS_I32,
    BOUNDS_I64,
    Layout::VarInt,
    BYTE,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    Layout::Bool,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    I32,
    IDENTIFIER,
    IDENTIFIER,
    IDENTIFIER,
    IDENTIFIER,
    IDENTIFIER,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
    EMPTY,
];

const COMMAND_NODE: Layout = Layout::Flags {
    width: FlagWidth::Byte,
    fields: &[
        When::always(Layout::List(&Layout::VarInt)),
        When::set(0x08, Layout::VarInt),
        When::equal(0x03, 0x01, STRING),
        When::equal(
            0x03,
            0x02,
            Layout::Record(&[STRING, Layout::Switch(&ARGUMENT_PROPERTIES)]),
        ),
        When::set(0x10, IDENTIFIER),
    ],
};

const PROPERTY: Layout = Layout::Record(&[STRING, STRING, Layout::Optional(&STRING)]);

const PLAYER_INFO_ACTIONS: [Layout; 8] = [
    Layout::Record(&[Layout::String(16), Layout::List(&PROPERTY)]),
    Layout::Optional(&Layout::Undescribed("a remote chat session")),
    Layout::VarInt,
    Layout::Bool,
    Layout::VarInt,
    Layout::Optional(&TEXT),
    Layout::VarInt,
    Layout::Bool,
];

const SECTION: Layout = Layout::Record(&[
    I16,
    Layout::Paletted(Palette {
        entries: 4096,
        min_indirect: 4,
        max_indirect: 8,
        direct: DirectBits::Fixed(15),
        longs: LongCount::Computed,
    }),
    Layout::Paletted(Palette {
        entries: 64,
        min_indirect: 1,
        max_indirect: 3,
        direct: DirectBits::Declared,
        longs: LongCount::Computed,
    }),
]);
const BLOCK_ENTITY: Layout = Layout::Record(&[I8, I16, Layout::VarInt, Layout::NbtOrEnd]);

const LIGHT: Layout = Layout::Record(&[
    Layout::List(&I64),
    Layout::List(&I64),
    Layout::List(&I64),
    Layout::List(&I64),
    Layout::List(&Layout::Bytes),
    Layout::List(&Layout::Bytes),
]);

const LOGIN_CLIENTBOUND: &[PacketLayout] = &[
    PacketLayout::new("login_compression", Layout::VarInt),
    PacketLayout::new(
        "login_finished",
        Layout::Record(&[UUID, Layout::String(16), Layout::List(&PROPERTY)]),
    ),
];

const PLAY_CLIENTBOUND: &[PacketLayout] = &[
    PacketLayout::new(
        "add_entity",
        Layout::Record(&[
            Layout::VarInt,
            UUID,
            Layout::VarInt,
            VEC3,
            ANGLE,
            ANGLE,
            ANGLE,
            Layout::VarInt,
            Layout::Repeat(3, &I16),
        ]),
    ),
    PacketLayout::new("block_update", Layout::Record(&[POSITION, Layout::VarInt])),
    PacketLayout::new(
        "commands",
        Layout::Record(&[Layout::List(&COMMAND_NODE), Layout::VarInt]),
    ),
    PacketLayout::new(
        "entity_position_sync",
        Layout::Record(&[Layout::VarInt, VEC3, VEC3, F32, F32, Layout::Bool]),
    ),
    PacketLayout::new(
        "level_chunk_with_light",
        Layout::Record(&[
            I32,
            I32,
            Layout::List(&Layout::Record(&[Layout::VarInt, Layout::List(&I64)])),
            Layout::Sized(&Layout::UntilEnd(&SECTION)),
            Layout::List(&BLOCK_ENTITY),
            LIGHT,
        ]),
    ),
    PacketLayout::new(
        "light_update",
        Layout::Record(&[Layout::VarInt, Layout::VarInt, LIGHT]),
    ),
    PacketLayout::new(
        "login",
        Layout::Record(&[
            I32,
            Layout::Bool,
            Layout::List(&IDENTIFIER),
            Layout::VarInt,
            Layout::VarInt,
            Layout::VarInt,
            Layout::Bool,
            Layout::Bool,
            Layout::Bool,
            Layout::VarInt,
            IDENTIFIER,
            I64,
            BYTE,
            I8,
            Layout::Bool,
            Layout::Bool,
            Layout::Optional(&GLOBAL_POS),
            Layout::VarInt,
            Layout::VarInt,
            Layout::Bool,
        ]),
    ),
    PacketLayout::new(
        "move_entity_pos",
        Layout::Record(&[Layout::VarInt, Layout::Repeat(3, &I16), Layout::Bool]),
    ),
    PacketLayout::new(
        "move_entity_pos_rot",
        Layout::Record(&[
            Layout::VarInt,
            Layout::Repeat(3, &I16),
            ANGLE,
            ANGLE,
            Layout::Bool,
        ]),
    ),
    PacketLayout::new(
        "move_entity_rot",
        Layout::Record(&[Layout::VarInt, ANGLE, ANGLE, Layout::Bool]),
    ),
    PacketLayout::new(
        "player_info_update",
        Layout::Masked {
            bits: 8,
            head: &UUID,
            fields: &PLAYER_INFO_ACTIONS,
        },
    ),
    PacketLayout::new(
        "recipe_book_add",
        Layout::Record(&[Layout::List(&RECIPE_BOOK_ENTRY), Layout::Bool]),
    ),
    PacketLayout::new("server_data", Layout::Undescribed("server_data")),
    PacketLayout::new(
        "set_default_spawn_position",
        Layout::Record(&[POSITION, F32]),
    ),
    PacketLayout::new(
        "set_entity_data",
        Layout::Record(&[Layout::VarInt, ENTITY_DATA]),
    ),
    PacketLayout::new(
        "set_entity_motion",
        Layout::Record(&[Layout::VarInt, Layout::Repeat(3, &I16)]),
    ),
    PacketLayout::new("set_time", Layout::Record(&[I64, I64, Layout::Bool])),
    PacketLayout::new(
        "update_advancements",
        Layout::Record(&[
            Layout::Bool,
            Layout::List(&Layout::Record(&[IDENTIFIER, ADVANCEMENT])),
            Layout::List(&IDENTIFIER),
            Layout::List(&Layout::Record(&[
                IDENTIFIER,
                Layout::List(&Layout::Record(&[STRING, Layout::Optional(&I64)])),
            ])),
            Layout::Bool,
        ]),
    ),
    PacketLayout::new(
        "update_recipes",
        Layout::Record(&[
            Layout::List(&Layout::Record(&[
                IDENTIFIER,
                Layout::List(&Layout::VarInt),
            ])),
            Layout::List(&Layout::Record(&[Layout::HolderSet, SLOT_DISPLAY])),
        ]),
    ),
];

const PLAY_SERVERBOUND: &[PacketLayout] =
    &[PacketLayout::new("accept_teleportation", Layout::VarInt)];

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const TABLES: &[PacketTable] = &[
    PacketTable {
        state: ConnectionState::Login,
        side: PacketSide::Clientbound,
        packets: LOGIN_CLIENTBOUND,
    },
    PacketTable {
        state: ConnectionState::Game,
        side: PacketSide::Clientbound,
        packets: PLAY_CLIENTBOUND,
    },
    PacketTable {
        state: ConnectionState::Game,
        side: PacketSide::Serverbound,
        packets: PLAY_SERVERBOUND,
    },
];

static INDEX: [Option<&PacketLayout>; PacketIndex::size(&NAMES)] =
    PacketIndex::resolve(&NAMES, TABLES, Some(&LAYOUTS_773));

pub(crate) static LAYOUTS_772: Layouts = Layouts {
    protocol: 772,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_772),
    base: Some(&LAYOUTS_773),
    stacks: SHAPES_772,
    entity_data: ENTITY_DATA_772,
    items: Some(&ITEM_772),
    data_component_types: Some(&DATA_COMPONENT_TYPE_772),
    data_component_predicate_types: Some(&DATA_COMPONENT_PREDICATE_TYPE_772),
    entity_types: Some(&mcrs_minecraft_entity_type_key::entity_type_keys::ENTITY_TYPE_772),
    block_entity_types: Some(
        &mcrs_minecraft_block_key::block_entity_type_keys::BLOCK_ENTITY_TYPE_772,
    ),
    particle_types: Some(&mcrs_minecraft_particle_key::particle_type_keys::PARTICLE_TYPE_772),
    slot_displays: Some(&mcrs_minecraft_recipe_key::slot_display_keys::SLOT_DISPLAY_772),
    attributes: Some(&mcrs_minecraft_attribute_key::attribute_keys::ATTRIBUTE_772),
    environment_attributes: None,
    test_environment_definition_types: Some(&mcrs_minecraft_game_registries::test_environment_definition_type_keys::TEST_ENVIRONMENT_DEFINITION_TYPE_772),
    entity_sub_predicate_types: Some(&mcrs_minecraft_predicate_key::entity_sub_predicate_type_keys::ENTITY_SUB_PREDICATE_TYPE_772),
    custom_stats: Some(&mcrs_minecraft_predicate_key::custom_stat_keys::CUSTOM_STAT_772),
    enchantment_effect_component_types: Some(&mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::ENCHANTMENT_EFFECT_COMPONENT_TYPE_772),
    enchantment_entity_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::ENCHANTMENT_ENTITY_EFFECT_TYPE_772),
    enchantment_level_based_value_types: Some(&mcrs_minecraft_enchantment_key::enchantment_level_based_value_type_keys::ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_772),
    enchantment_location_based_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_location_based_effect_type_keys::ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_772),
    enchantment_value_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_value_effect_type_keys::ENCHANTMENT_VALUE_EFFECT_TYPE_772),
    consume_effect_types: Some(
        &mcrs_minecraft_item_component_key::consume_effect_type_keys::CONSUME_EFFECT_TYPE_772,
    ),
    decorated_pot_patterns: Some(&crate::registry_ids::v772::decorated_pot_pattern::KEYS),
    default_patches: None,
    component_defaults: None,
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
