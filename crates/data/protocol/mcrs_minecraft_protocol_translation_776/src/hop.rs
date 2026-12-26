use mcrs_minecraft_chunk::SECTION_COUNTS_BYTES;
use mcrs_minecraft_protocol::PROTOCOL_26_2;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776::play_serverbound as upward;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::EntityDataRules;
use mcrs_minecraft_protocol_translation_rules::{
    ChunkLight, ChunkRules, DirectStates, HookRow, Hooks, Hop, NodeChecks, SectionCounts,
    command_tree, creative_slot_packet, decode_tags, dropped, registry_data, section_blocks_update,
    suggestion_name, tags,
};

use crate::body::HOVERS;
use crate::state::State;
use crate::{chunk, clientbound, commands, configuration, entity, particle, serverbound, stack};

const CHUNK: ChunkRules = ChunkRules {
    counts: SectionCounts {
        read: SECTION_COUNTS_BYTES,
        kept: SECTION_COUNTS_BYTES,
    },
    light: ChunkLight::Words,
    direct_states: DirectStates::RegistryWidth,
    saved: Some(chunk::saved),
    ..ChunkRules::KEPT
};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_26_2,
    session: SESSION,
    entities: &[],
    hovers: &HOVERS,
    stacks: &stack::RULES,
    chunk: CHUNK,
    quarts: None,
    entity_data: EntityDataRules::KEPT,
    down: Hooks {
        phases: &[],
        packets: DOWN,
    },
    up: Hooks {
        phases: &[],
        packets: UP,
    },
};

const _: () = assert!(HOP.unique(), "a key of the hop 776 table has two rules");

const SESSION: &[i32] = &[source::CONTAINER_SET_CONTENT, source::CONTAINER_SET_SLOT];

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        |c, f| registry_data(c, f, configuration::before, configuration::entry),
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| tags(c, decode_tags(f.body)?, &[], configuration::claim),
    ),
    HookRow::play(source::LIGHT_UPDATE, chunk::light_update),
    HookRow::play(source::BLOCK_ENTITY_DATA, chunk::block_entity_data),
    HookRow::play(source::LOGIN, clientbound::login),
    HookRow::play(source::RESPAWN, clientbound::respawn),
    HookRow::play_packet_only(source::ENTITY_POSITION_SYNC, &[], |c, f| {
        entity::position_sync(c.session, f.body, &mut c.out)
    }),
    HookRow::play_packet_only(source::MOVE_ENTITY_POS, &[], |c, f| {
        entity::relative_move(entity::Move::Pos, f.body, &mut c.out)
    }),
    HookRow::play_packet_only(source::MOVE_ENTITY_POS_ROT, &[], |c, f| {
        entity::relative_move(entity::Move::PosRot, f.body, &mut c.out)
    }),
    HookRow::play_packet_only(source::MOVE_ENTITY_ROT, &[], |c, f| {
        entity::relative_move(entity::Move::Rot, f.body, &mut c.out)
    }),
    HookRow::play_packet_only(source::ADD_ENTITY, &[target::SET_ENTITY_DATA], |c, f| {
        entity::add_entity(&c.hop.down, f.body, &mut c.out)
    }),
    HookRow::play_packet_only(source::SET_ENTITY_DATA, &[], |c, f| {
        entity::entity_data(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        particle::level_particles(c.hop, c.session, c.rebuilt, f.body, &mut c.out)
    }),
    HookRow::play(source::PLAYER_POSITION, clientbound::player_position),
    HookRow::play(source::EXPLODE, clientbound::explode),
    HookRow::play_packet_only(source::SWING_ANIMATION, &[target::ANIMATE], |c, f| {
        clientbound::swing(c.session, f.body, &mut c.out)
    }),
    HookRow::play_packet_only(source::ANIMATE, &[], |c, f| {
        clientbound::animate(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::LEVEL_EVENT, clientbound::level_event),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, section_blocks_update),
    HookRow::play(source::PLAYER_CHAT, |c, f| {
        clientbound::player_chat(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::COMMANDS, |c, f| {
        command_tree(c, f, NodeChecks::Lenient, commands::parser, suggestion_name)
    }),
    HookRow::play(source::DEBUG_BLOCK_VALUE, dropped),
    HookRow::play(source::DEBUG_CHUNK_VALUE, dropped),
    HookRow::play(source::DEBUG_ENTITY_VALUE, dropped),
    HookRow::play(source::DEBUG_EVENT, dropped),
    HookRow::play(source::AWARD_STATS, clientbound::award_stats),
    HookRow::play_packet_only(source::MAP_ITEM_DATA, &[], |c, f| {
        clientbound::map_item_data(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        tags(c, decode_tags(f.body)?, &[], configuration::claim)
    }),
];

const UP: &[HookRow<State>] = &[
    HookRow::play(
        upward::ACCEPT_TELEPORTATION,
        serverbound::accept_teleportation,
    ),
    HookRow::play(
        upward::MOVE_PLAYER_POS_ROT,
        serverbound::move_player_pos_rot,
    ),
    HookRow::play(upward::SWING, serverbound::swing),
    HookRow::play(upward::CLIENT_TICK_END, serverbound::client_tick_end),
    HookRow::play(upward::USE_ITEM_ON, serverbound::used),
    HookRow::play(upward::USE_ITEM, serverbound::used),
    HookRow::play(upward::INTERACT, serverbound::used),
    HookRow::play(upward::PLAYER_ACTION, serverbound::player_action),
    HookRow::play(upward::SIGN_UPDATE, serverbound::sign_update_packet),
    HookRow::play(upward::CONTAINER_CLICK, serverbound::container_click),
    HookRow::play(upward::SET_CREATIVE_MODE_SLOT, |c, f| {
        creative_slot_packet(c, f, &stack::RULES)
    }),
];
