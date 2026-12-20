use alloc::vec::Vec;

use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_core::ids::v777::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_translation_core::ids::v777::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v777::play_serverbound as upward;
use mcrs_minecraft_protocol_translation_core::ids::v778::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_translation_core::ids::v778::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::{v777, v778};
use mcrs_minecraft_protocol_translation_rules::{
    FilterMask, HookRow, Hooks, Hop, PhaseHook, TextPacket, TextRow, dropped,
};
use mcrs_minecraft_random::zoom::FiddleCache;

use crate::configuration::HOVERS;
use crate::{chunk, clientbound, commands, configuration, serverbound, stack};

#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) jukebox_windows: Vec<i32>,
    pub(crate) fiddles: FiddleCache,
    pub(crate) held: Vec<u8>,
}

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_26_3,
    session: SESSION,
    texts: TEXTS,
    hovers: &HOVERS,
    stacks: &stack::RULES,
    down: Hooks {
        phases: &[PhaseHook {
            phase: Phase::Configuration,
            hook: configuration::release_held,
        }],
        packets: DOWN,
    },
    up: Hooks {
        phases: &[],
        packets: UP,
    },
};

const _: () = assert!(HOP.unique(), "a key of the hop 777 table has two rules");

const SESSION: &[i32] = &[
    source::ADD_ENTITY,
    source::ADD_ENTITY_MOTION,
    source::CONTAINER_CLOSE,
    source::CONTAINER_SET_CONTENT,
    source::CONTAINER_SET_DATA,
    source::CONTAINER_SET_SLOT,
    source::OPEN_SCREEN,
    source::REMOVE_ENTITIES,
    source::SET_ENTITY_DATA,
];

const TEXTS: &[TextRow] = &[
    TextRow::new(
        Phase::Login,
        v778::login_clientbound::LOGIN_DISCONNECT,
        v777::login_clientbound::LOGIN_DISCONNECT,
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
        source::DISGUISED_CHAT,
        target::DISGUISED_CHAT,
        TextPacket::DisguisedChat,
    ),
    TextRow::play(
        source::SET_PLAYER_TEAM,
        target::SET_PLAYER_TEAM,
        TextPacket::Team,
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
        TextPacket::PlayerChat(FilterMask::Bytes),
    ),
];

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        |c, f| {
            chunk::configure(&mut c.session.dimensions, f.body)?;
            configuration::registry_data(c, f.body).map(|()| true)
        },
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| {
            configuration::tags_packet(c, configuration_target::UPDATE_TAGS, f.body).map(|()| true)
        },
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::COMMANDS,
        dropped,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::TRANSFER,
        |c, f| {
            configuration::transfer(
                c.session,
                configuration_target::TRANSFER,
                f.body,
                &mut c.out,
            )
        },
    ),
    HookRow::play(source::LOGIN, |c, f| {
        c.session.dimensions.enter_login(f.body)?;
        clientbound::login(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::RESPAWN, |c, f| {
        c.session.dimensions.enter_respawn(f.body)?;
        clientbound::respawn(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, chunk::level_chunk_packet),
    HookRow::play(source::CHUNKS_BIOMES, chunk::chunks_biomes_packet),
    HookRow::play(source::BLOCK_UPDATE, |c, f| {
        chunk::block_update(c, target::BLOCK_UPDATE, f.body)
    }),
    HookRow::play(source::ADD_TRANSIENT_BLOCK, |c, f| {
        chunk::block_update(c, target::ADD_TRANSIENT_BLOCK, f.body)
    }),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, chunk::section_blocks_update),
    HookRow::play(source::BLOCK_EVENT, chunk::block_event),
    HookRow::play(source::LEVEL_EVENT, chunk::level_event_packet),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        configuration::tags_packet(c, target::UPDATE_TAGS, f.body).map(|()| true)
    }),
    HookRow::play(source::COMMANDS, |c, f| {
        commands::down(c.hop, c.session, f.body, &mut c.out).map(|()| true)
    }),
    HookRow::play(source::ENTITY_POSITION_SYNC, |c, f| {
        clientbound::position_sync(&mut c.session.edits, f.body, &mut c.out)
    }),
    HookRow::play(source::MOVE_ENTITY_POS, |c, f| {
        clientbound::relative_move(
            &mut c.session.edits,
            target::MOVE_ENTITY_POS,
            f.body,
            &mut c.out,
        )
    }),
    HookRow::play(source::MOVE_ENTITY_POS_ROT, |c, f| {
        clientbound::relative_move(
            &mut c.session.edits,
            target::MOVE_ENTITY_POS_ROT,
            f.body,
            &mut c.out,
        )
    }),
    HookRow::play(source::EXPLODE, |c, f| {
        clientbound::lossy(c, target::EXPLODE, f.body, clientbound::explosion)
    }),
    HookRow::play(source::TRANSFER, |c, f| {
        configuration::transfer(c.session, target::TRANSFER, f.body, &mut c.out)
    }),
    HookRow::play(source::UPDATE_MOB_EFFECT, |c, f| {
        clientbound::mob_effect_packet(c, target::UPDATE_MOB_EFFECT, f.body)
    }),
    HookRow::play(source::REMOVE_MOB_EFFECT, |c, f| {
        clientbound::mob_effect_packet(c, target::REMOVE_MOB_EFFECT, f.body)
    }),
    HookRow::play(source::SOUND, |c, f| {
        clientbound::sound(c, target::SOUND, f.body)
    }),
    HookRow::play(source::SOUND_ENTITY, |c, f| {
        clientbound::sound(c, target::SOUND_ENTITY, f.body)
    }),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        clientbound::lossy(c, target::LEVEL_PARTICLES, f.body, clientbound::particle)
    }),
    HookRow::play(source::AWARD_STATS, |c, f| {
        clientbound::award_stats(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::DEBUG_BLOCK_VALUE, dropped),
    HookRow::play(source::DEBUG_CHUNK_VALUE, dropped),
    HookRow::play(source::DEBUG_ENTITY_VALUE, dropped),
    HookRow::play(source::DEBUG_EVENT, dropped),
    HookRow::play(source::ADD_ENTITY, clientbound::add_entity_packet),
    HookRow::play(source::ADD_ENTITY_MOTION, |c, f| {
        clientbound::knockback(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::OPEN_SCREEN, clientbound::open_screen),
    HookRow::play(source::CONTAINER_SET_CONTENT, clientbound::container),
    HookRow::play(source::CONTAINER_SET_SLOT, clientbound::container),
    HookRow::play(source::CONTAINER_SET_DATA, clientbound::container),
    HookRow::play(source::CONTAINER_CLOSE, clientbound::container),
    HookRow::play(source::REMOVE_ENTITIES, clientbound::remove_entities),
    HookRow::play(source::SET_ENTITY_DATA, |c, f| {
        clientbound::entity_data(c.hop, c.session, f.body, &mut c.out)
    }),
];

const UP: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        v777::configuration_serverbound::SELECT_KNOWN_PACKS,
        serverbound::no_known_packs,
    ),
    HookRow::play(upward::PLAYER_ACTION, serverbound::player_action),
    HookRow::play(
        upward::SET_CREATIVE_MODE_SLOT,
        serverbound::creative_slot_packet,
    ),
    HookRow::play(upward::CONTAINER_CLICK, serverbound::container_click_packet),
];
