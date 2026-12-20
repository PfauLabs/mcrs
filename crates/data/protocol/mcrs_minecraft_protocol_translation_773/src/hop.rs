use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_core::ids::v773::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::ids::v774::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_rules::{
    FilterMask, HookRow, Hooks, Hop, TextPacket, TextRow,
};

use crate::saved::HOVERS;
use crate::state::State;
use crate::{chunk, clientbound, configuration, entity, screen, stack};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_1_21_9,
    session: &[
        source::ADD_ENTITY,
        source::REMOVE_ENTITIES,
        source::SET_ENTITY_DATA,
        source::OPEN_SCREEN,
        source::MOUNT_SCREEN_OPEN,
        source::CONTAINER_CLOSE,
        source::CONTAINER_SET_CONTENT,
        source::CONTAINER_SET_DATA,
        source::CONTAINER_SET_SLOT,
        source::SET_TIME,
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

const _: () = assert!(HOP.unique(), "a key of the hop 773 table has two rules");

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
        configuration::registry_data,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        configuration::update_tags,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::FINISH_CONFIGURATION,
        configuration::finish_configuration,
    ),
    HookRow::play(source::UPDATE_TAGS, configuration::play_update_tags),
    HookRow::play(source::OPEN_SCREEN, screen::open_screen),
    HookRow::play(source::MOUNT_SCREEN_OPEN, screen::mount_screen_open),
    HookRow::play(source::CONTAINER_CLOSE, screen::container),
    HookRow::play(source::CONTAINER_SET_CONTENT, screen::container),
    HookRow::play(source::CONTAINER_SET_DATA, screen::container),
    HookRow::play(source::CONTAINER_SET_SLOT, screen::container),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, chunk::level_chunk),
    HookRow::play(source::BLOCK_ENTITY_DATA, chunk::block_entity_data),
    HookRow::play(source::ADD_ENTITY, entity::add_entity_packet),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::REMOVE_ENTITIES, entity::remove_entities),
    HookRow::play(source::SET_TIME, entity::set_time),
    HookRow::play(source::ENTITY_EVENT, entity::entity_event),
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
    HookRow::play(source::LEVEL_PARTICLES, clientbound::level_particles),
    HookRow::play(source::INITIALIZE_BORDER, clientbound::initialize_border),
    HookRow::play(source::SET_BORDER_LERP_SIZE, clientbound::border_lerp_size),
    HookRow::play(
        source::SET_BORDER_WARNING_DELAY,
        clientbound::border_warning_delay,
    ),
    HookRow::play(source::UPDATE_MOB_EFFECT, |c, f| {
        clientbound::mob_effect_packet(c, target::UPDATE_MOB_EFFECT, f.body)
    }),
    HookRow::play(source::REMOVE_MOB_EFFECT, |c, f| {
        clientbound::mob_effect_packet(c, target::REMOVE_MOB_EFFECT, f.body)
    }),
];

const UP: &[HookRow<State>] = &[
    HookRow::play(older::CONTAINER_CLICK, stack::container_click),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, stack::creative_slot_packet),
];
