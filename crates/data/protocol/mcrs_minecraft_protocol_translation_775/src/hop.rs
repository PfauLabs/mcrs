use mcrs_minecraft_protocol::PROTOCOL_26_1;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_core::ids::v775::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_serverbound as upward;
use mcrs_minecraft_protocol_translation_core::ids::v776::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::{v775, v776};
use mcrs_minecraft_protocol_translation_rules::{
    FilterMask, Handled, HookRow, Hooks, Hop, TextPacket, TextRow, block_entity_data, dropped,
};

use crate::body;
use crate::body::HOVERS;
use crate::{chunk, clientbound, configuration, entity, login, serverbound, stack};

pub static HOP: Hop<()> = Hop {
    protocol: PROTOCOL_26_1,
    session: &[source::ENTITY_EVENT],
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

const _: () = assert!(HOP.unique(), "a key of the hop 775 table has two rules");

const TEXTS: &[TextRow] = &[
    TextRow::new(
        Phase::Login,
        v776::login_clientbound::LOGIN_DISCONNECT,
        v775::login_clientbound::LOGIN_DISCONNECT,
        TextPacket::JsonText,
    ),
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
        source::OPEN_SCREEN,
        target::OPEN_SCREEN,
        TextPacket::OpenScreen,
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

const DOWN: &[HookRow<()>] = &[
    HookRow::new(
        Phase::Login,
        v776::login_clientbound::LOGIN_FINISHED,
        login::finished,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        configuration::registry_data_packet,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| configuration::tags_packet(c, configuration_target::UPDATE_TAGS, f.body),
    ),
    HookRow::play(source::LOGIN, clientbound::login),
    HookRow::play(source::RESPAWN, clientbound::respawn),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, |c, f| {
        chunk::level_chunk(c.hop, c.session, f.body, &mut c.out).map(|()| Handled::Done)
    }),
    HookRow::play(source::BLOCK_ENTITY_DATA, |c, f| {
        block_entity_data(
            c.hop,
            c.session,
            target::BLOCK_ENTITY_DATA,
            body::keys,
            f.body,
            &mut c.out,
        )
        .map(|()| Handled::Done)
    }),
    HookRow::play(source::BLOCK_UPDATE, |c, f| {
        chunk::block_update(c.hop, &mut c.session.edits, f.body, &mut c.out).map(|()| Handled::Done)
    }),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, |c, f| {
        chunk::section_blocks_update(c.hop, &mut c.session.edits, f.body, &mut c.out)
            .map(|()| Handled::Done)
    }),
    HookRow::play(source::BLOCK_EVENT, chunk::block_event),
    HookRow::play(source::LEVEL_EVENT, |c, f| {
        chunk::level_event(c.hop, &mut c.session.edits, f.body, &mut c.out).map(|()| Handled::Done)
    }),
    HookRow::play(source::SOUND, |c, f| {
        clientbound::sound(c, target::SOUND, f.body)
    }),
    HookRow::play(source::SOUND_ENTITY, |c, f| {
        clientbound::sound(c, target::SOUND_ENTITY, f.body)
    }),
    HookRow::play(source::EXPLODE, clientbound::explode),
    HookRow::play(source::SET_PLAYER_TEAM, clientbound::player_team),
    HookRow::play(source::UPDATE_ATTRIBUTES, clientbound::update_attributes),
    HookRow::play(source::AWARD_STATS, clientbound::award_stats),
    HookRow::play(source::COMMANDS, clientbound::commands),
    HookRow::play(source::ADD_ENTITY, clientbound::add_entity_packet),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::ENTITY_EVENT, entity::entity_event),
    HookRow::play(source::LEVEL_PARTICLES, clientbound::level_particles),
    HookRow::play(source::DEBUG_BLOCK_VALUE, dropped),
    HookRow::play(source::DEBUG_CHUNK_VALUE, dropped),
    HookRow::play(source::DEBUG_ENTITY_VALUE, dropped),
    HookRow::play(source::DEBUG_EVENT, dropped),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        configuration::tags_packet(c, target::UPDATE_TAGS, f.body)
    }),
];

const UP: &[HookRow<()>] = &[
    HookRow::new(
        Phase::Configuration,
        v775::configuration_serverbound::SELECT_KNOWN_PACKS,
        serverbound::no_known_packs,
    ),
    HookRow::play(upward::SPECTATE_ENTITY, serverbound::spectate),
    HookRow::play(upward::CONTAINER_CLICK, serverbound::container_click_packet),
    HookRow::play(
        upward::DEBUG_SUBSCRIPTION_REQUEST,
        serverbound::debug_subscriptions,
    ),
    HookRow::play(upward::SET_CREATIVE_MODE_SLOT, stack::creative_slot_packet),
];
