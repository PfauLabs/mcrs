use mcrs_minecraft_protocol::PROTOCOL_1_21_11;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v774::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, PhaseHook, decode_tags, dropped, no_after, no_claim, registry_data, tags,
};

use crate::body::HOVERS;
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
        |c, f| {
            registry_data(
                c,
                f,
                configuration_target::REGISTRY_DATA,
                configuration::before,
                configuration::entry,
            )
        },
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| {
            let packet = decode_tags(f.body)?;
            tags(
                c,
                configuration_target::UPDATE_TAGS,
                packet,
                &configuration::ADDED_TAGS,
                no_claim,
                no_after,
            )
        },
    ),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        let packet = decode_tags(f.body)?;
        tags(
            c,
            target::UPDATE_TAGS,
            packet,
            &configuration::ADDED_TAGS,
            no_claim,
            no_after,
        )
    }),
    HookRow::play(source::LOGIN, clientbound::login),
    HookRow::play(source::RESPAWN, clientbound::respawn),
    HookRow::play(source::GAME_EVENT, clientbound::game_event),
    HookRow::play(source::SET_TIME, clientbound::set_time),
    HookRow::play(source::GAME_RULE_VALUES, dropped),
    HookRow::play(source::LOW_DISK_SPACE_WARNING, clientbound::low_disk_space),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, chunk::level_chunk_packet),
    HookRow::play(source::BLOCK_ENTITY_DATA, chunk::block_entity_data),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, chunk::section_blocks_update),
    HookRow::play(source::LEVEL_EVENT, chunk::level_event_packet),
    HookRow::play(source::EXPLODE, clientbound::explode),
    HookRow::play(source::AWARD_STATS, clientbound::award_stats),
    HookRow::play(source::COMMANDS, clientbound::commands),
    HookRow::play(source::ADD_ENTITY, clientbound::add_entity_packet),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::LEVEL_PARTICLES, clientbound::level_particles),
];

const UP: &[HookRow<State>] = &[
    HookRow::play(older::INTERACT, serverbound::interact_packet),
    HookRow::play(older::CONTAINER_CLICK, serverbound::container_click_packet),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, stack::creative_slot_packet),
];
