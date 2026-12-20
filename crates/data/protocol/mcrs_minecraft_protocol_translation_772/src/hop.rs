use mcrs_minecraft_protocol::PROTOCOL_1_21_7;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_core::ids::v772::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_translation_core::ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v772::{
    configuration_serverbound as older_configuration, play_serverbound as older,
};
use mcrs_minecraft_protocol_translation_core::ids::v773::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_translation_rules::{
    FilterMask, HookRow, Hooks, Hop, TextPacket, TextRow,
};

use crate::saved::HOVERS;
use crate::state::State;
use crate::{chunk, clientbound, configuration, npc, serverbound, stack};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_1_21_7,
    session: &[
        source::ADD_ENTITY,
        source::REMOVE_ENTITIES,
        source::SET_ENTITY_DATA,
        source::SET_EQUIPMENT,
        source::ROTATE_HEAD,
        source::MOVE_ENTITY_POS,
        source::MOVE_ENTITY_POS_ROT,
        source::MOVE_ENTITY_ROT,
        source::ENTITY_POSITION_SYNC,
        source::TELEPORT_ENTITY,
        source::BUNDLE_DELIMITER,
    ],
    layouts: None,
    texts: TEXTS,
    hovers: &HOVERS,
    stacks: &stack::RULES,
    down: Hooks {
        phases: &[],
        packets: DOWN,
    },
    up: Hooks {
        phases: &[],
        packets: UP,
    },
};

const _: () = assert!(HOP.unique(), "a key of the hop 772 table has two rules");

const TEXTS: &[TextRow] = &[
    TextRow::configuration(
        configuration_source::DISCONNECT,
        configuration_target::DISCONNECT,
        TextPacket::Text,
    ),
    TextRow::configuration(
        configuration_source::SERVER_LINKS,
        configuration_target::SERVER_LINKS,
        TextPacket::ServerLinks,
    ),
    TextRow::configuration(
        configuration_source::SHOW_DIALOG,
        configuration_target::SHOW_DIALOG,
        TextPacket::Dialog,
    ),
    TextRow::configuration(
        configuration_source::RESOURCE_PACK_PUSH,
        configuration_target::RESOURCE_PACK_PUSH,
        TextPacket::ResourcePackPush,
    ),
    TextRow::play(source::SYSTEM_CHAT, target::SYSTEM_CHAT, TextPacket::Text),
    TextRow::play(
        source::SET_ACTION_BAR_TEXT,
        target::SET_ACTION_BAR_TEXT,
        TextPacket::Text,
    ),
    TextRow::play(
        source::SET_TITLE_TEXT,
        target::SET_TITLE_TEXT,
        TextPacket::Text,
    ),
    TextRow::play(
        source::SET_SUBTITLE_TEXT,
        target::SET_SUBTITLE_TEXT,
        TextPacket::Text,
    ),
    TextRow::play(source::DISCONNECT, target::DISCONNECT, TextPacket::Text),
    TextRow::play(source::TAB_LIST, target::TAB_LIST, TextPacket::TabList),
    TextRow::play(
        source::OPEN_SCREEN,
        target::OPEN_SCREEN,
        TextPacket::OpenScreen,
    ),
    TextRow::play(
        source::PLAYER_COMBAT_KILL,
        target::PLAYER_COMBAT_KILL,
        TextPacket::CombatKill,
    ),
    TextRow::play(
        source::DISGUISED_CHAT,
        target::DISGUISED_CHAT,
        TextPacket::DisguisedChat,
    ),
    TextRow::play(
        source::PLAYER_INFO_UPDATE,
        target::PLAYER_INFO_UPDATE,
        TextPacket::PlayerInfoUpdate,
    ),
    TextRow::play(
        source::COMMAND_SUGGESTIONS,
        target::COMMAND_SUGGESTIONS,
        TextPacket::CommandSuggestions,
    ),
    TextRow::play(
        source::SERVER_LINKS,
        target::SERVER_LINKS,
        TextPacket::ServerLinks,
    ),
    TextRow::play(
        source::MAP_ITEM_DATA,
        target::MAP_ITEM_DATA,
        TextPacket::MapItemData,
    ),
    TextRow::play(
        source::SHOW_DIALOG,
        target::SHOW_DIALOG,
        TextPacket::DialogHolder,
    ),
    TextRow::play(
        source::BOSS_EVENT,
        target::BOSS_EVENT,
        TextPacket::BossEvent,
    ),
    TextRow::play(
        source::SET_OBJECTIVE,
        target::SET_OBJECTIVE,
        TextPacket::Objective,
    ),
    TextRow::play(source::SET_SCORE, target::SET_SCORE, TextPacket::Score),
    TextRow::play(source::SERVER_DATA, target::SERVER_DATA, TextPacket::Text),
    TextRow::play(
        source::RESOURCE_PACK_PUSH,
        target::RESOURCE_PACK_PUSH,
        TextPacket::ResourcePackPush,
    ),
    TextRow::play(
        source::TEST_INSTANCE_BLOCK_STATUS,
        target::TEST_INSTANCE_BLOCK_STATUS,
        TextPacket::Text,
    ),
    TextRow::play(
        source::PLAYER_CHAT,
        target::PLAYER_CHAT,
        TextPacket::PlayerChat(FilterMask::Words),
    ),
];

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        configuration::registry,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        configuration::update_tags,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::CODE_OF_CONDUCT,
        configuration::conduct,
    ),
    HookRow::play(source::UPDATE_TAGS, configuration::play_update_tags),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, chunk::level_chunk_packet),
    HookRow::play(source::BLOCK_ENTITY_DATA, chunk::block_entity),
    HookRow::play(source::BLOCK_UPDATE, chunk::block_update),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, chunk::section_blocks_update),
    HookRow::play(source::BLOCK_EVENT, chunk::block_event),
    HookRow::play(source::LEVEL_EVENT, chunk::level_event_packet),
    HookRow::play(source::SOUND, |c, f| {
        clientbound::sound(c, target::SOUND, f.body)
    }),
    HookRow::play(source::SOUND_ENTITY, |c, f| {
        clientbound::sound(c, target::SOUND_ENTITY, f.body)
    }),
    HookRow::play(source::EXPLODE, clientbound::explode),
    HookRow::play(source::AWARD_STATS, clientbound::award_stats),
    HookRow::play(source::COMMANDS, clientbound::commands),
    HookRow::play(source::SET_PLAYER_TEAM, clientbound::player_team),
    HookRow::play(source::LEVEL_PARTICLES, clientbound::level_particles_packet),
    HookRow::play(source::PLAYER_POSITION, clientbound::player_position_packet),
    HookRow::play(source::PLAYER_ROTATION, clientbound::player_rotation_packet),
    HookRow::play(
        source::SET_DEFAULT_SPAWN_POSITION,
        clientbound::default_spawn_position,
    ),
    HookRow::play(source::SET_ENTITY_MOTION, clientbound::entity_motion),
    HookRow::play(source::ADD_ENTITY, npc::session_packet),
    HookRow::play(source::REMOVE_ENTITIES, npc::session_packet),
    HookRow::play(source::SET_ENTITY_DATA, npc::session_packet),
    HookRow::play(source::SET_EQUIPMENT, npc::session_packet),
    HookRow::play(source::ROTATE_HEAD, npc::session_packet),
    HookRow::play(source::MOVE_ENTITY_POS, npc::session_packet),
    HookRow::play(source::MOVE_ENTITY_POS_ROT, npc::session_packet),
    HookRow::play(source::MOVE_ENTITY_ROT, npc::session_packet),
    HookRow::play(source::ENTITY_POSITION_SYNC, npc::session_packet),
    HookRow::play(source::TELEPORT_ENTITY, npc::session_packet),
    HookRow::play(source::BUNDLE_DELIMITER, npc::session_packet),
];

const UP: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        older_configuration::CUSTOM_CLICK_ACTION,
        serverbound::click,
    ),
    HookRow::play(older::DEBUG_SAMPLE_SUBSCRIPTION, serverbound::debug_sample),
    HookRow::play(older::CONTAINER_CLICK, serverbound::click_container),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, stack::creative_slot_packet),
];
