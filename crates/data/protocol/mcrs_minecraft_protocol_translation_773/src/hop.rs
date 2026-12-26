use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v773::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::EntityDataRules;
use mcrs_minecraft_protocol_translation_rules::block_entity_data_counted;
use mcrs_minecraft_protocol_translation_rules::{
    ChunkRules, HookRow, Hooks, Hop, award_stats_round_trip, commands, container_click,
    creative_slot_packet, explode, level_particles, map_particle,
};

use crate::saved::{self, HOVERS};
use crate::state::State;
use crate::{clientbound, configuration, entity, stack};

const CHUNK: ChunkRules = ChunkRules {
    saved: Some(|tag| saved::keys(&saved::HOVERS, tag)),
    ..ChunkRules::KEPT
};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_1_21_9,
    session: &[
        source::OPEN_SCREEN,
        source::MOUNT_SCREEN_OPEN,
        source::CONTAINER_CLOSE,
        source::CONTAINER_SET_CONTENT,
        source::CONTAINER_SET_DATA,
        source::CONTAINER_SET_SLOT,
        source::SET_TIME,
    ],
    entities: &[
        source::ADD_ENTITY,
        source::REMOVE_ENTITIES,
        source::SET_ENTITY_DATA,
    ],
    hovers: &HOVERS,
    stacks: &stack::RULES,
    chunk: CHUNK,
    quarts: None,
    entity_data: EntityDataRules {
        index: entity::data_index,
        holds: |_| false,
    },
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
    HookRow::play(source::OPEN_SCREEN, entity::open_screen),
    HookRow::play(source::MOUNT_SCREEN_OPEN, entity::mount_screen_open),
    HookRow::play(source::CONTAINER_CLOSE, entity::container),
    HookRow::play(source::CONTAINER_SET_CONTENT, entity::container),
    HookRow::play(source::CONTAINER_SET_DATA, entity::container),
    HookRow::play(source::CONTAINER_SET_SLOT, entity::container),
    HookRow::play(source::BLOCK_ENTITY_DATA, |c, f| {
        block_entity_data_counted(c, f, |tag| saved::keys(&saved::HOVERS, tag))
    }),
    HookRow::play(source::ADD_ENTITY, entity::add_entity_packet),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::REMOVE_ENTITIES, entity::remove_entities),
    HookRow::play(source::SET_TIME, entity::set_time),
    HookRow::play_packet_only(source::ENTITY_EVENT, &[], entity::entity_event),
    HookRow::play(source::EXPLODE, |c, f| {
        explode(c, f, clientbound::explosion)
    }),
    HookRow::play(source::AWARD_STATS, award_stats_round_trip),
    HookRow::play(source::COMMANDS, commands),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        level_particles(c, f, |stacks, e| map_particle(stacks, e, stack::down))
    }),
    HookRow::play(source::INITIALIZE_BORDER, clientbound::initialize_border),
    HookRow::play(source::SET_BORDER_LERP_SIZE, clientbound::border_lerp_size),
    HookRow::play(
        source::SET_BORDER_WARNING_DELAY,
        clientbound::border_warning_delay,
    ),
];

const UP: &[HookRow<State>] = &[
    HookRow::play(older::CONTAINER_CLICK, container_click),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, |c, f| {
        creative_slot_packet(c, f, &stack::RULES)
    }),
];
