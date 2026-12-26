use mcrs_minecraft_attribute_key::attribute_keys::ATTRIBUTE_778;
use mcrs_minecraft_block_key::block_entity_type_keys::BLOCK_ENTITY_TYPE_778;
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::ENCHANTMENT_EFFECT_COMPONENT_TYPE_778;
use mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::ENCHANTMENT_ENTITY_EFFECT_TYPE_778;
use mcrs_minecraft_enchantment_key::enchantment_level_based_value_type_keys::ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_778;
use mcrs_minecraft_enchantment_key::enchantment_location_based_effect_type_keys::ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_778;
use mcrs_minecraft_enchantment_key::enchantment_value_effect_type_keys::ENCHANTMENT_VALUE_EFFECT_TYPE_778;
use mcrs_minecraft_environment_key::environment_attribute_keys::ENVIRONMENT_ATTRIBUTE_778;
use mcrs_minecraft_game_registries::test_environment_definition_type_keys::TEST_ENVIRONMENT_DEFINITION_TYPE_778;
use mcrs_minecraft_item_component_key::consume_effect_type_keys::CONSUME_EFFECT_TYPE_778;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_778;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_778;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_protocol_field::ENTITY_DATA_778;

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
use crate::layout::IdKind;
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
use crate::layout::TextForm;
use crate::layout::UUID;
use crate::layout::When;
use crate::layout::argument_layouts;
use mcrs_minecraft_command_tree::COMMAND_ARGUMENTS_778;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_778 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_778 as SERVERBOUND_NAMES;

const VEC3: Layout = Layout::Repeat(3, &F64);
const GLOBAL_POS: Layout = Layout::Record(&[IDENTIFIER, POSITION]);

const ENTITY_DATA: Layout = Layout::Terminated {
    end: 0xFF,
    item: &Layout::EntityData(ENTITY_DATA_778),
};

const SLOT_DISPLAY: Layout = Layout::Switch(&SLOT_DISPLAYS);

static SLOT_DISPLAYS: [Layout; 11] = [
    EMPTY,
    EMPTY,
    Layout::Switch(&SLOT_DISPLAYS),
    Layout::Record(&[Layout::Switch(&SLOT_DISPLAYS), Layout::VarInt]),
    Layout::VarInt,
    Layout::Template,
    Layout::HolderSet,
    Layout::Record(&[
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Switch(&SLOT_DISPLAYS),
    ]),
    Layout::Record(&[
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Holder(&Layout::Undescribed("an inline trim pattern")),
    ]),
    Layout::Record(&[
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Switch(&SLOT_DISPLAYS),
    ]),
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
    Layout::Template,
    Layout::VarInt,
    Layout::Flags {
        width: FlagWidth::Int,
        fields: &[When::set(0x01, IDENTIFIER)],
    },
]);

const ADVANCEMENT: Layout = Layout::Record(&[
    Layout::Optional(&IDENTIFIER),
    Layout::Optional(&ADVANCEMENT_DISPLAY),
    Layout::List(&Layout::List(&STRING)),
    Layout::Bool,
]);

const ARGUMENT_PROPERTIES: [Layout; COMMAND_ARGUMENTS_778.count()] =
    argument_layouts(&COMMAND_ARGUMENTS_778);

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
        When::set(
            0x10,
            Layout::Switch(&[EMPTY, EMPTY, EMPTY, EMPTY, Layout::List(&STRING)]),
        ),
    ],
};

const HASHED_STACK: Layout = Layout::Record(&[
    Layout::VarInt,
    Layout::VarInt,
    Layout::List(&Layout::Record(&[Layout::VarInt, I32])),
    Layout::List(&Layout::VarInt),
]);

const PROPERTY: Layout = Layout::Record(&[STRING, STRING, Layout::Optional(&STRING)]);

const PLAYER_INFO_ACTIONS: [Layout; 8] = [
    Layout::Record(&[Layout::String(16), Layout::List(&PROPERTY)]),
    Layout::Optional(&Layout::Record(&[UUID, I64, Layout::Bytes, Layout::Bytes])),
    Layout::VarInt,
    Layout::Bool,
    Layout::VarInt,
    Layout::Optional(&TEXT),
    Layout::VarInt,
    Layout::Bool,
];

const SECTION: Layout = Layout::Record(&[
    I16,
    I16,
    Layout::Paletted(Palette {
        entries: 4096,
        min_indirect: 4,
        max_indirect: 8,
        direct: DirectBits::Fixed(16),
        longs: LongCount::Computed,
    }),
    Layout::Paletted(Palette {
        entries: 4096,
        min_indirect: 1,
        max_indirect: 8,
        direct: DirectBits::Declared,
        longs: LongCount::Computed,
    }),
]);

const BLOCK_ENTITY: Layout = Layout::Record(&[I8, I16, Layout::VarInt, Layout::NbtOrEnd]);

const LIGHT: Layout = Layout::Record(&[
    Layout::Bytes,
    Layout::Bytes,
    Layout::Bytes,
    Layout::Bytes,
    Layout::List(&Layout::Bytes),
    Layout::List(&Layout::Bytes),
]);

const RELATIVE_MOVE: Layout = Layout::Counted {
    shift: 1,
    none: &Layout::Repeat(3, &I16),
    head: &Layout::Bool,
    item: &Layout::Record(&[Layout::VarInt, Layout::Repeat(3, &I16)]),
};

const TEXT_REST: Layout = Layout::Record(&[TEXT, Layout::Rest]);
const DIALOG: Layout = Layout::Text(TextForm::Dialog);
const SOUND_EVENT: Layout = Layout::Record(&[IDENTIFIER, Layout::Optional(&F32)]);
const SOUND: Layout = Layout::Record(&[
    Layout::IdHolder(IdKind::SoundEvent, &SOUND_EVENT),
    Layout::Rest,
]);
const MOB_EFFECT: Layout =
    Layout::Record(&[Layout::VarInt, Layout::Id(IdKind::MobEffect), Layout::Rest]);
const BLOCK_STATE_UPDATE: Layout =
    Layout::Record(&[POSITION, Layout::Id(IdKind::BlockState), Layout::Rest]);
const CHAT_DECORATION: Layout = Layout::Record(&[STRING, Layout::List(&Layout::VarInt), TEXT]);
pub(crate) const CHAT_TYPE: Layout = Layout::Record(&[
    Layout::Holder(&Layout::Record(&[CHAT_DECORATION, CHAT_DECORATION])),
    TEXT,
    Layout::Optional(&TEXT),
]);
const NUMBER_FORMAT: Layout = Layout::Optional(&Layout::Switch(&[EMPTY, TEXT, TEXT]));
const OBJECTIVE: Layout = Layout::Record(&[TEXT, Layout::VarInt, NUMBER_FORMAT, Layout::Rest]);
const TEAM: Layout = Layout::Record(&[TEXT, TEXT, TEXT, Layout::Rest]);
const SERVER_LINKS: Layout = Layout::Record(&[
    Layout::List(&Layout::Record(&[
        Layout::Switch(&[TEXT, Layout::VarInt]),
        STRING,
    ])),
    Layout::Rest,
]);
const RESOURCE_PACK_PUSH: Layout = Layout::Record(&[
    UUID,
    STRING,
    STRING,
    BYTE,
    Layout::Optional(&TEXT),
    Layout::Rest,
]);

const HANDSHAKE: &[PacketLayout] = &[PacketLayout::new(
    "intention",
    Layout::Record(&[Layout::VarInt, Layout::String(255), I16, Layout::VarInt]),
)];

const LOGIN_CLIENTBOUND: &[PacketLayout] = &[
    PacketLayout::new(
        "login_disconnect",
        Layout::Record(&[Layout::Text(TextForm::Json), Layout::Rest]),
    ),
    PacketLayout::new("setup_compression", Layout::VarInt),
    PacketLayout::new(
        "login_finished",
        Layout::Record(&[
            UUID,
            Layout::String(16),
            Layout::List(&PROPERTY),
            UUID,
            BYTE,
        ]),
    ),
];

const LOGIN_SERVERBOUND: &[PacketLayout] = &[
    PacketLayout::new("hello", Layout::Record(&[Layout::String(16), UUID])),
    PacketLayout::new("login_acknowledged", EMPTY),
];

const CUSTOM_PAYLOAD: Layout = Layout::Record(&[IDENTIFIER, Layout::Rest]);
const KNOWN_PACKS: Layout = Layout::List(&Layout::Record(&[STRING, STRING, STRING]));

const CONFIGURATION_CLIENTBOUND: &[PacketLayout] = &[
    PacketLayout::new("custom_payload", CUSTOM_PAYLOAD),
    PacketLayout::new("disconnect", TEXT),
    PacketLayout::new("finish_configuration", EMPTY),
    PacketLayout::new(
        "registry_data",
        Layout::Record(&[
            IDENTIFIER,
            Layout::List(&Layout::Record(&[
                IDENTIFIER,
                Layout::Optional(&Layout::Nbt),
            ])),
        ]),
    ),
    PacketLayout::new("resource_pack_push", RESOURCE_PACK_PUSH),
    PacketLayout::new("select_known_packs", KNOWN_PACKS),
    PacketLayout::new("server_links", SERVER_LINKS),
    PacketLayout::new("show_dialog", Layout::Record(&[DIALOG, Layout::Rest])),
    PacketLayout::new("update_enabled_features", Layout::List(&IDENTIFIER)),
    PacketLayout::new(
        "update_tags",
        Layout::List(&Layout::Record(&[
            IDENTIFIER,
            Layout::List(&Layout::Record(&[
                IDENTIFIER,
                Layout::List(&Layout::VarInt),
            ])),
        ])),
    ),
];

const CONFIGURATION_SERVERBOUND: &[PacketLayout] = &[
    PacketLayout::new(
        "client_information",
        Layout::Record(&[
            Layout::String(16),
            BYTE,
            Layout::VarInt,
            Layout::Bool,
            BYTE,
            Layout::VarInt,
            Layout::Bool,
            Layout::Bool,
            Layout::VarInt,
        ]),
    ),
    PacketLayout::new("custom_payload", CUSTOM_PAYLOAD),
    PacketLayout::new("finish_configuration", EMPTY),
    PacketLayout::new("select_known_packs", KNOWN_PACKS),
];

const PLAY_CLIENTBOUND: &[PacketLayout] = &[
    PacketLayout::new(
        "add_entity",
        Layout::Record(&[
            Layout::VarInt,
            UUID,
            Layout::VarInt,
            VEC3,
            Layout::PackedVector,
            ANGLE,
            ANGLE,
            ANGLE,
            Layout::VarInt,
        ]),
    ),
    PacketLayout::new("add_transient_block", BLOCK_STATE_UPDATE),
    PacketLayout::new(
        "block_event",
        Layout::Record(&[
            POSITION,
            BYTE,
            BYTE,
            Layout::Id(IdKind::Block),
            Layout::Rest,
        ]),
    ),
    PacketLayout::new("block_update", BLOCK_STATE_UPDATE),
    PacketLayout::new(
        "boss_event",
        Layout::Record(&[
            UUID,
            Layout::Switch(&[
                TEXT_REST,
                Layout::Rest,
                Layout::Rest,
                TEXT_REST,
                Layout::Rest,
                Layout::Rest,
                Layout::Rest,
            ]),
        ]),
    ),
    PacketLayout::new("bundle_delimiter", EMPTY),
    PacketLayout::new(
        "change_difficulty",
        Layout::Record(&[Layout::VarInt, Layout::Bool]),
    ),
    PacketLayout::new("chunk_batch_finished", Layout::VarInt),
    PacketLayout::new("chunk_batch_start", EMPTY),
    PacketLayout::new(
        "command_suggestions",
        Layout::Record(&[
            Layout::VarInt,
            Layout::VarInt,
            Layout::VarInt,
            Layout::List(&Layout::Record(&[STRING, Layout::Optional(&TEXT)])),
            Layout::Rest,
        ]),
    ),
    PacketLayout::new(
        "commands",
        Layout::Record(&[Layout::List(&COMMAND_NODE), Layout::VarInt]),
    ),
    PacketLayout::new(
        "container_set_content",
        Layout::Record(&[
            Layout::VarInt,
            Layout::VarInt,
            Layout::List(&Layout::Stack),
            Layout::Stack,
        ]),
    ),
    PacketLayout::new(
        "container_set_slot",
        Layout::Record(&[Layout::VarInt, Layout::VarInt, I16, Layout::Stack]),
    ),
    PacketLayout::new("disconnect", TEXT),
    PacketLayout::new(
        "disguised_chat",
        Layout::Record(&[TEXT, CHAT_TYPE, Layout::Rest]),
    ),
    PacketLayout::new("entity_event", Layout::Record(&[I32, BYTE])),
    PacketLayout::new(
        "entity_position_sync",
        Layout::Record(&[
            Layout::VarInt,
            Layout::Switch(&[
                VEC3,
                Layout::Record(&[
                    Layout::List(&Layout::Record(&[VEC3, Layout::VarInt])),
                    Layout::Bool,
                ]),
            ]),
            F32,
            F32,
            F32,
            Layout::Bool,
        ]),
    ),
    PacketLayout::new("game_event", Layout::Record(&[BYTE, F32])),
    PacketLayout::new(
        "initialize_border",
        Layout::Undescribed("initialize_border"),
    ),
    PacketLayout::new("keep_alive", I64),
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
        "level_event",
        Layout::Record(&[I32, POSITION, I32, Layout::Bool]),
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
            Layout::VarInt,
            Layout::VarInt,
            Layout::Bool,
            Layout::Optional(&GLOBAL_POS),
            Layout::VarInt,
            Layout::VarInt,
            Layout::Bool,
            Layout::Bool,
        ]),
    ),
    PacketLayout::new(
        "map_item_data",
        Layout::Record(&[
            Layout::VarInt,
            Layout::Fixed(2),
            Layout::Optional(&Layout::List(&Layout::Record(&[
                Layout::VarInt,
                Layout::Fixed(3),
                Layout::Optional(&TEXT),
            ]))),
            Layout::Rest,
        ]),
    ),
    PacketLayout::new(
        "move_entity_pos",
        Layout::Record(&[Layout::VarInt, RELATIVE_MOVE]),
    ),
    PacketLayout::new(
        "move_entity_pos_rot",
        Layout::Record(&[Layout::VarInt, RELATIVE_MOVE, ANGLE, ANGLE]),
    ),
    PacketLayout::new(
        "move_entity_rot",
        Layout::Record(&[Layout::VarInt, Layout::Bool, ANGLE, ANGLE]),
    ),
    PacketLayout::new(
        "open_screen",
        Layout::Record(&[Layout::VarInt, Layout::Id(IdKind::Menu), TEXT, Layout::Rest]),
    ),
    PacketLayout::new("player_abilities", Layout::Record(&[BYTE, F32, F32])),
    PacketLayout::new(
        "player_chat",
        Layout::Record(&[
            Layout::VarInt,
            UUID,
            Layout::VarInt,
            Layout::Optional(&Layout::Fixed(256)),
            STRING,
            I64,
            I64,
            Layout::List(&Layout::Holder(&Layout::Fixed(256))),
            Layout::Optional(&TEXT),
            Layout::Switch(&[EMPTY, EMPTY, Layout::Bytes]),
            CHAT_TYPE,
            Layout::Rest,
        ]),
    ),
    PacketLayout::new(
        "player_combat_kill",
        Layout::Record(&[Layout::VarInt, TEXT, Layout::Rest]),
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
        "player_position",
        Layout::Record(&[Layout::VarInt, VEC3, VEC3, F32, F32, I32]),
    ),
    PacketLayout::new("post_effects", Layout::List(&IDENTIFIER)),
    PacketLayout::new(
        "recipe_book_add",
        Layout::Record(&[Layout::List(&RECIPE_BOOK_ENTRY), Layout::Bool]),
    ),
    PacketLayout::new("recipe_book_settings", Layout::Repeat(8, &Layout::Bool)),
    PacketLayout::new("remove_entities", Layout::List(&Layout::VarInt)),
    PacketLayout::new("remove_mob_effect", MOB_EFFECT),
    PacketLayout::new("resource_pack_push", RESOURCE_PACK_PUSH),
    PacketLayout::new("rotate_head", Layout::Record(&[Layout::VarInt, ANGLE])),
    PacketLayout::new(
        "section_blocks_update",
        Layout::Record(&[I64, Layout::List(&Layout::VarLong)]),
    ),
    PacketLayout::new("server_data", TEXT_REST),
    PacketLayout::new("server_links", SERVER_LINKS),
    PacketLayout::new("set_action_bar_text", TEXT_REST),
    PacketLayout::new(
        "set_chunk_cache_center",
        Layout::Record(&[Layout::VarInt, Layout::VarInt]),
    ),
    PacketLayout::new("set_cursor_item", Layout::Stack),
    PacketLayout::new(
        "set_default_spawn_position",
        Layout::Record(&[IDENTIFIER, POSITION, F32, F32]),
    ),
    PacketLayout::new(
        "set_entity_data",
        Layout::Record(&[Layout::VarInt, ENTITY_DATA]),
    ),
    PacketLayout::new(
        "set_entity_motion",
        Layout::Record(&[Layout::VarInt, Layout::PackedVector]),
    ),
    PacketLayout::new(
        "set_equipment",
        Layout::Record(&[Layout::VarInt, Layout::Continued(&Layout::Stack)]),
    ),
    PacketLayout::new(
        "set_experience",
        Layout::Record(&[F32, Layout::VarInt, Layout::VarInt]),
    ),
    PacketLayout::new("set_health", Layout::Record(&[F32, Layout::VarInt, F32])),
    PacketLayout::new("set_held_slot", Layout::VarInt),
    PacketLayout::new(
        "set_objective",
        Layout::Record(&[
            STRING,
            Layout::Switch(&[OBJECTIVE, Layout::Rest, OBJECTIVE]),
        ]),
    ),
    PacketLayout::new(
        "set_player_inventory",
        Layout::Record(&[Layout::VarInt, Layout::Stack]),
    ),
    PacketLayout::new(
        "set_player_team",
        Layout::Record(&[
            STRING,
            Layout::Switch(&[TEAM, Layout::Rest, TEAM, Layout::Rest, Layout::Rest]),
        ]),
    ),
    PacketLayout::new(
        "set_score",
        Layout::Record(&[
            STRING,
            STRING,
            Layout::VarInt,
            Layout::Optional(&TEXT),
            NUMBER_FORMAT,
            Layout::Rest,
        ]),
    ),
    PacketLayout::new("set_subtitle_text", TEXT_REST),
    PacketLayout::new(
        "set_time",
        Layout::Record(&[
            I64,
            Layout::List(&Layout::Record(&[
                Layout::VarInt,
                Layout::VarLong,
                F32,
                F32,
            ])),
        ]),
    ),
    PacketLayout::new("set_title_text", TEXT_REST),
    PacketLayout::new(
        "show_dialog",
        Layout::Record(&[Layout::Holder(&DIALOG), Layout::Rest]),
    ),
    PacketLayout::new("sound", SOUND),
    PacketLayout::new("sound_entity", SOUND),
    PacketLayout::new("system_chat", TEXT_REST),
    PacketLayout::new("tab_list", Layout::Record(&[TEXT, TEXT, Layout::Rest])),
    PacketLayout::new("test_instance_block_status", TEXT_REST),
    PacketLayout::new("ticking_state", Layout::Record(&[F32, Layout::Bool])),
    PacketLayout::new("ticking_step", Layout::VarInt),
    PacketLayout::new(
        "update_advancements",
        Layout::Record(&[
            Layout::Bool,
            Layout::List(&Layout::Record(&[IDENTIFIER, ADVANCEMENT, F32, F32])),
            Layout::List(&IDENTIFIER),
            Layout::List(&Layout::Record(&[
                IDENTIFIER,
                Layout::List(&Layout::Record(&[STRING, Layout::Optional(&I64)])),
            ])),
            Layout::Bool,
        ]),
    ),
    PacketLayout::new(
        "update_attributes",
        Layout::Record(&[
            Layout::VarInt,
            Layout::List(&Layout::Record(&[
                Layout::VarInt,
                F64,
                Layout::List(&Layout::Record(&[IDENTIFIER, F64, Layout::VarInt])),
            ])),
        ]),
    ),
    PacketLayout::new("update_mob_effect", MOB_EFFECT),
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

const PLAY_SERVERBOUND: &[PacketLayout] = &[
    PacketLayout::new(
        "accept_teleportation",
        Layout::Record(&[Layout::VarInt, VEC3, F32, F32]),
    ),
    PacketLayout::new("chunk_batch_received", F32),
    PacketLayout::new("client_tick_end", EMPTY),
    PacketLayout::new(
        "container_click",
        Layout::Record(&[
            Layout::VarInt,
            Layout::VarInt,
            I16,
            BYTE,
            Layout::VarInt,
            Layout::List(&Layout::Record(&[I16, Layout::Optional(&HASHED_STACK)])),
            Layout::Optional(&HASHED_STACK),
        ]),
    ),
    PacketLayout::new("container_close", Layout::VarInt),
    PacketLayout::new("move_player_pos", Layout::Record(&[VEC3, BYTE])),
    PacketLayout::new(
        "move_player_pos_rot",
        Layout::Record(&[VEC3, F32, F32, BYTE]),
    ),
    PacketLayout::new("move_player_rot", Layout::Record(&[F32, F32, BYTE])),
    PacketLayout::new("move_player_status_only", BYTE),
    PacketLayout::new("player_loaded", EMPTY),
];

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const TABLES: &[PacketTable] = &[
    PacketTable {
        state: ConnectionState::Handshaking,
        side: PacketSide::Serverbound,
        packets: HANDSHAKE,
    },
    PacketTable {
        state: ConnectionState::Login,
        side: PacketSide::Clientbound,
        packets: LOGIN_CLIENTBOUND,
    },
    PacketTable {
        state: ConnectionState::Login,
        side: PacketSide::Serverbound,
        packets: LOGIN_SERVERBOUND,
    },
    PacketTable {
        state: ConnectionState::Configuration,
        side: PacketSide::Clientbound,
        packets: CONFIGURATION_CLIENTBOUND,
    },
    PacketTable {
        state: ConnectionState::Configuration,
        side: PacketSide::Serverbound,
        packets: CONFIGURATION_SERVERBOUND,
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
    PacketIndex::resolve(&NAMES, TABLES, None);

pub(crate) static LAYOUTS_778: Layouts = Layouts {
    protocol: 778,
    command_arguments: &COMMAND_ARGUMENTS_778,
    level_particles_head: None,
    particles: Some(&mcrs_minecraft_particle::PARTICLES_778),
    base: None,
    stacks: SHAPES,
    entity_data: ENTITY_DATA_778,
    items: None,
    data_component_types: &DATA_COMPONENT_TYPE_778,
    data_component_predicate_types: &DATA_COMPONENT_PREDICATE_TYPE_778,
    entity_types: None,
    block_entity_types: Some(&BLOCK_ENTITY_TYPE_778),
    particle_types: None,
    slot_displays: None,
    attributes: Some(&ATTRIBUTE_778),
    environment_attributes: Some(&ENVIRONMENT_ATTRIBUTE_778),
    test_environment_definition_types: Some(&TEST_ENVIRONMENT_DEFINITION_TYPE_778),
    entity_sub_predicate_types: None,
    custom_stats: None,
    enchantment_effect_component_types: Some(&ENCHANTMENT_EFFECT_COMPONENT_TYPE_778),
    enchantment_entity_effect_types: Some(&ENCHANTMENT_ENTITY_EFFECT_TYPE_778),
    enchantment_level_based_value_types: Some(&ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_778),
    enchantment_location_based_effect_types: Some(&ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_778),
    enchantment_value_effect_types: Some(&ENCHANTMENT_VALUE_EFFECT_TYPE_778),
    consume_effect_types: &CONSUME_EFFECT_TYPE_778,
    decorated_pot_patterns: None,
    default_patches: None,
    component_defaults: None,
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
