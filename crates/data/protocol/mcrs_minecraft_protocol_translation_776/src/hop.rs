use alloc::vec::Vec;

use mcrs_minecraft_protocol::PROTOCOL_26_2;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_core::ids::v776::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_serverbound as upward;
use mcrs_minecraft_protocol_translation_core::ids::v777::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_translation_core::ids::v777::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::{v776, v777};
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, PhaseHook, TextPacket, TextRow, dropped,
};

use crate::body::HOVERS;
use crate::serverbound::InboundState;
use crate::{chunk, clientbound, commands, configuration, entity, particle, serverbound, stack};

#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) decorated_pot_patterns: Vec<Option<u16>>,
    pub(crate) inbound: InboundState,
}

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_26_2,
    session: SESSION,
    texts: TEXTS,
    hovers: &HOVERS,
    stacks: &stack::RULES,
    down: Hooks {
        phases: &[],
        packets: DOWN,
    },
    up: Hooks {
        phases: &[PhaseHook {
            phase: Phase::Game,
            hook: serverbound::pending_teleport,
        }],
        packets: UP,
    },
};

const _: () = assert!(HOP.unique(), "a key of the hop 776 table has two rules");

const SESSION: &[i32] = &[source::CONTAINER_SET_CONTENT, source::CONTAINER_SET_SLOT];

const TEXTS: &[TextRow] = &[
    TextRow::new(
        Phase::Login,
        v777::login_clientbound::LOGIN_DISCONNECT,
        v776::login_clientbound::LOGIN_DISCONNECT,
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
];

const DOWN: &[HookRow<State>] = &[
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
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, chunk::level_chunk_packet),
    HookRow::play(source::LIGHT_UPDATE, chunk::light_update),
    HookRow::play(source::BLOCK_ENTITY_DATA, chunk::block_entity_data),
    HookRow::play(source::LOGIN, clientbound::login),
    HookRow::play(source::RESPAWN, clientbound::respawn),
    HookRow::play(source::ENTITY_POSITION_SYNC, |c, f| {
        entity::position_sync(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::MOVE_ENTITY_POS, |c, f| {
        entity::relative_move(&mut c.session.edits, entity::Move::Pos, f.body, &mut c.out)
    }),
    HookRow::play(source::MOVE_ENTITY_POS_ROT, |c, f| {
        entity::relative_move(
            &mut c.session.edits,
            entity::Move::PosRot,
            f.body,
            &mut c.out,
        )
    }),
    HookRow::play(source::MOVE_ENTITY_ROT, |c, f| {
        entity::relative_move(&mut c.session.edits, entity::Move::Rot, f.body, &mut c.out)
    }),
    HookRow::play(source::ADD_ENTITY, |c, f| {
        entity::add_entity(&c.hop.down, &mut c.session.edits, f.body, &mut c.out)
    }),
    HookRow::play(source::SET_ENTITY_DATA, |c, f| {
        entity::entity_data(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        particle::level_particles(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::EXPLODE, clientbound::explode),
    HookRow::play(source::SWING_ANIMATION, |c, f| {
        clientbound::swing(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::ANIMATE, |c, f| {
        clientbound::animate(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::LEVEL_EVENT, |c, f| {
        clientbound::level_event(&c.hop.down, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::BLOCK_UPDATE, clientbound::block_update),
    HookRow::play(
        source::SECTION_BLOCKS_UPDATE,
        clientbound::section_blocks_update,
    ),
    HookRow::play(source::BLOCK_EVENT, clientbound::block_event),
    HookRow::play(source::SOUND, |c, f| {
        clientbound::sound(c, target::SOUND, f.body)
    }),
    HookRow::play(source::SOUND_ENTITY, |c, f| {
        clientbound::sound(c, target::SOUND_ENTITY, f.body)
    }),
    HookRow::play(source::PLAYER_CHAT, |c, f| {
        clientbound::player_chat(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::COMMANDS, |c, f| {
        commands::down(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::DEBUG_BLOCK_VALUE, dropped),
    HookRow::play(source::DEBUG_CHUNK_VALUE, dropped),
    HookRow::play(source::DEBUG_ENTITY_VALUE, dropped),
    HookRow::play(source::DEBUG_EVENT, dropped),
    HookRow::play(source::AWARD_STATS, |c, f| {
        clientbound::award_stats(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::MAP_ITEM_DATA, |c, f| {
        clientbound::map_item_data(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        configuration::tags_packet(c, target::UPDATE_TAGS, f.body)
    }),
];

const UP: &[HookRow<State>] = &[
    HookRow::play(
        upward::ACCEPT_TELEPORTATION,
        serverbound::accept_teleportation_packet,
    ),
    HookRow::play(upward::SWING, serverbound::swing),
    HookRow::play(upward::CLIENT_TICK_END, serverbound::client_tick_end),
    HookRow::play(upward::USE_ITEM_ON, serverbound::used),
    HookRow::play(upward::USE_ITEM, serverbound::used),
    HookRow::play(upward::INTERACT, serverbound::used),
    HookRow::play(upward::PLAYER_ACTION, serverbound::player_action),
    HookRow::play(upward::SIGN_UPDATE, serverbound::sign_update_packet),
    HookRow::play(upward::CONTAINER_CLICK, serverbound::container_click_packet),
    HookRow::play(
        upward::SET_CREATIVE_MODE_SLOT,
        serverbound::creative_slot_packet,
    ),
];
