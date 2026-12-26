use mcrs_minecraft_protocol::PROTOCOL_1_21_5;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v770::configuration_serverbound as older_configuration;
use mcrs_minecraft_protocol_serverbound::packet_ids::v770::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::EntityDataRules;
use mcrs_minecraft_protocol_translation_rules::{
    BlockEntityTypes, ChunkRules, HookRow, Hooks, Hop, LevelEvents, NodeChecks, award_stats_merged,
    block_entity_data, command_tree_with, container_click, creative_slot_packet, dropped, explode,
    item_cooldown, level_event, level_particles, map_explosion_without_blocks, map_particle,
    no_known_packs, section_blocks_update, suggestion_name, update_tags,
};

use crate::data::KEY_SUBSTITUTES;

use crate::body::{self, HOVERS};
use crate::state::State;
use crate::{clientbound, commands, configuration, dialog, entity, serverbound, stack};

const CHUNK: ChunkRules = ChunkRules {
    types: BlockEntityTypes::Mapped,
    saved: Some(body::saved),
    ..ChunkRules::KEPT
};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_1_21_5,
    session: &[],
    entities: &[
        source::ADD_ENTITY,
        source::REMOVE_ENTITIES,
        source::SET_ENTITY_DATA,
        source::UPDATE_ATTRIBUTES,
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

const _: () = assert!(HOP.unique(), "a key of the hop 770 table has two rules");

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        configuration::registry,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| update_tags(c, f, &configuration::ADDED_TAGS),
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::SHOW_DIALOG,
        dialog::show,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::CLEAR_DIALOG,
        dropped,
    ),
    HookRow::play(source::SHOW_DIALOG, dropped),
    HookRow::play(source::CLEAR_DIALOG, dropped),
    HookRow::play(source::WAYPOINT, dropped),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        update_tags(c, f, &configuration::ADDED_TAGS)
    }),
    HookRow::play(source::BLOCK_ENTITY_DATA, |c, f| {
        let target = c.target()?;
        block_entity_data(c.hop, c.session, target, body::saved, f.body, &mut c.out)
    }),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, section_blocks_update),
    HookRow::play(source::LEVEL_EVENT, |c, f| {
        level_event(c, f, LevelEvents::UNCHANGED)
    }),
    HookRow::play(source::EXPLODE, |c, f| {
        explode(c, f, |stacks, e| {
            map_explosion_without_blocks(stacks, &KEY_SUBSTITUTES, e, stack::down)
        })
    }),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        level_particles(c, f, |stacks, e| map_particle(stacks, e, stack::down))
    }),
    HookRow::play(source::SOUND, clientbound::sound),
    HookRow::play(source::SOUND_ENTITY, clientbound::sound),
    HookRow::play(source::STOP_SOUND, clientbound::stop_sound),
    HookRow::play(source::COOLDOWN, |c, f| {
        item_cooldown(c, f, &KEY_SUBSTITUTES)
    }),
    HookRow::play(source::AWARD_STATS, award_stats_merged),
    HookRow::play(source::COMMANDS, |c, f| {
        command_tree_with(
            c,
            f,
            NodeChecks::Lenient,
            commands::parser,
            suggestion_name,
            commands::finish,
        )
    }),
    HookRow::play(source::ADD_ENTITY, entity::add_entity),
    HookRow::play(source::REMOVE_ENTITIES, entity::remove_entities),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::UPDATE_ATTRIBUTES, entity::update_attributes),
];

const UP: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        older_configuration::SELECT_KNOWN_PACKS,
        no_known_packs,
    ),
    HookRow::play(older::PLAYER_COMMAND, serverbound::player_command),
    HookRow::play(older::CONTAINER_CLICK, container_click),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, |c, f| {
        creative_slot_packet(c, f, &stack::RULES)
    }),
];
