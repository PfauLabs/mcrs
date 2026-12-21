use mcrs_minecraft_protocol::PROTOCOL_1_21_7;
use mcrs_minecraft_protocol_clientbound::level_event;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v772::{
    configuration_serverbound as older_configuration, play_serverbound as older,
};
use mcrs_minecraft_protocol_serverbound::packet_ids::v773::play_serverbound as newer_serverbound;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, LevelEvents, award_stats_round_trip, commands, container_click,
    creative_slot_packet, decode_tags, explode, level_event, level_particles, no_before, no_claim,
    registry_data, section_blocks_update, tags,
};

use crate::saved::HOVERS;
use crate::state::State;
use crate::{chunk, clientbound, configuration, entity, npc, serverbound, stack};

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

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        |c, f| registry_data(c, f, no_before, configuration::entry),
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| tags(c, decode_tags(f.body)?, &[], no_claim),
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::CODE_OF_CONDUCT,
        configuration::conduct,
    ),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        tags(c, decode_tags(f.body)?, &[], no_claim)
    }),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, chunk::level_chunk_packet),
    HookRow::play(source::BLOCK_ENTITY_DATA, chunk::block_entity),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, section_blocks_update),
    HookRow::play(source::LEVEL_EVENT, |c, f| {
        level_event(
            c,
            f,
            LevelEvents {
                renames: &[],
                dropped: &[],
                block_state: &level_event::BLOCK_STATE_777,
            },
        )
    }),
    HookRow::play(source::EXPLODE, |c, f| {
        explode(c, f, clientbound::explosion)
    }),
    HookRow::play(source::AWARD_STATS, award_stats_round_trip),
    HookRow::play(source::COMMANDS, commands),
    HookRow::play(source::SET_PLAYER_TEAM, clientbound::player_team),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        level_particles(c, f, entity::particle)
    }),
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
    HookRow::play(older::CONTAINER_CLICK, container_click),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, |c, f| {
        creative_slot_packet(
            c,
            f,
            &stack::RULES,
            newer_serverbound::SET_CREATIVE_MODE_SLOT,
        )
    }),
];
