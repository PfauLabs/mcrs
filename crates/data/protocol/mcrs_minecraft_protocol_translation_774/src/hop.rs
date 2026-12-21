use mcrs_minecraft_protocol::PROTOCOL_1_21_11;
use mcrs_minecraft_protocol_clientbound::level_event;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v774::play_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v775::play_serverbound as newer_serverbound;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, LevelEvents, OptionsLoss, PhaseHook, award_stats_merged,
    block_entity_data_counted, commands, container_click, creative_slot_packet, decode_tags,
    dropped, explode, level_event, level_particles, map_particle, no_claim, registry_data,
    section_blocks_update, tags,
};

use crate::body::{self, HOVERS};
use crate::state::State;
use crate::{chunk, clientbound, configuration, entity, serverbound, stack};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_1_21_11,
    session: &[source::SET_TIME],
    hovers: &HOVERS,
    stacks: &stack::RULES,
    down: Hooks {
        phases: &[],
        packets: DOWN,
    },
    up: Hooks {
        phases: &[PhaseHook {
            phase: Phase::Game,
            hook: serverbound::clear_interact_at,
        }],
        packets: UP,
    },
};

const _: () = assert!(HOP.unique(), "a key of the hop 774 table has two rules");

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        |c, f| registry_data(c, f, configuration::before, configuration::entry),
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| {
            tags(
                c,
                decode_tags(f.body)?,
                &configuration::ADDED_TAGS,
                no_claim,
            )
        },
    ),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        tags(
            c,
            decode_tags(f.body)?,
            &configuration::ADDED_TAGS,
            no_claim,
        )
    }),
    HookRow::play(source::LOGIN, clientbound::login),
    HookRow::play(source::RESPAWN, clientbound::respawn),
    HookRow::play(source::GAME_EVENT, clientbound::game_event),
    HookRow::play(source::SET_TIME, clientbound::set_time),
    HookRow::play(source::GAME_RULE_VALUES, dropped),
    HookRow::play(source::LOW_DISK_SPACE_WARNING, clientbound::low_disk_space),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, chunk::level_chunk_packet),
    HookRow::play(source::BLOCK_ENTITY_DATA, |c, f| {
        block_entity_data_counted(c, f, body::keys)
    }),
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
    HookRow::play(source::AWARD_STATS, award_stats_merged),
    HookRow::play(source::COMMANDS, commands),
    HookRow::play(source::ADD_ENTITY, clientbound::add_entity_packet),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        level_particles(c, f, |stacks, e| {
            map_particle(stacks, e, stack::template_down, OptionsLoss::Counted)
        })
    }),
];

const UP: &[HookRow<State>] = &[
    HookRow::play(older::INTERACT, serverbound::interact_packet),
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
