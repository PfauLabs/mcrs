use mcrs_minecraft_chunk::SECTION_COUNTS_BYTES;
use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777::play_serverbound as upward;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::EntityDataRules;
use mcrs_minecraft_protocol_translation_rules::Handled;
use mcrs_minecraft_protocol_translation_rules::{
    ChunkRules, HookRow, Hooks, Hop, LevelEvents, NodeChecks, PhaseHook, SectionCounts,
    award_stats_round_trip, command_tree, creative_slot_packet, dropped, level_event,
    no_known_packs, section_blocks_update, update_tags,
};

use crate::configuration::HOVERS;
use crate::state::State;
use crate::{chunk, clientbound, commands, configuration, serverbound, stack};

const CHUNK: ChunkRules = ChunkRules {
    counts: SectionCounts {
        read: SECTION_COUNTS_BYTES,
        kept: SECTION_COUNTS_BYTES,
    },
    ..ChunkRules::KEPT
};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_26_3,
    session: SESSION,
    entities: &[
        source::ADD_ENTITY,
        source::REMOVE_ENTITIES,
        source::SET_ENTITY_DATA,
    ],
    hovers: &HOVERS,
    stacks: &stack::RULES,
    chunk: CHUNK,
    quarts: Some(chunk::section_quarts),
    entity_data: EntityDataRules {
        index: clientbound::data_index,
        holds: |_| false,
    },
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
    source::ADD_ENTITY_MOTION,
    source::CONTAINER_CLOSE,
    source::CONTAINER_SET_CONTENT,
    source::CONTAINER_SET_DATA,
    source::CONTAINER_SET_SLOT,
    source::OPEN_SCREEN,
];

const ZOMBIE_BECOMES_DROWNED: i32 = 1040;
const HUSK_BECOMES_ZOMBIE: i32 = 1041;
const POINTED_DRIPSTONE_LANDS: i32 = 1045;
const ICICLE_LANDS: i32 = 1055;
const ZOMBIE_BECOMES_FROSTBITE: i32 = 1056;
const FROSTBITE_BECOMES_ZOMBIE: i32 = 1057;
const DROWNED_BECOMES_ZOMBIE: i32 = 1058;

const RENAMED_LEVEL_EVENTS: [(i32, i32); 4] = [
    (ICICLE_LANDS, POINTED_DRIPSTONE_LANDS),
    (ZOMBIE_BECOMES_FROSTBITE, ZOMBIE_BECOMES_DROWNED),
    (FROSTBITE_BECOMES_ZOMBIE, HUSK_BECOMES_ZOMBIE),
    (DROWNED_BECOMES_ZOMBIE, HUSK_BECOMES_ZOMBIE),
];

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        |c, f| {
            chunk::configure(&mut c.session.registries, f.body)?;
            configuration::registry_data(c, f.body).map(|()| Handled::Done)
        },
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| update_tags(c, f, &configuration::ADDED_TAGS),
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
        c.session.enter_login(f.body)?;
        clientbound::login(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::RESPAWN, |c, f| {
        c.session.enter_respawn(f.body)?;
        clientbound::respawn(c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::CHUNKS_BIOMES, chunk::chunks_biomes_packet),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, section_blocks_update),
    HookRow::play(source::LEVEL_EVENT, |c, f| {
        level_event(
            c,
            f,
            LevelEvents {
                renames: &RENAMED_LEVEL_EVENTS,
                dropped: &[],
                block_state: &[2001, 2014, 3008],
            },
        )
    }),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        update_tags(c, f, &configuration::ADDED_TAGS)
    }),
    HookRow::play(source::COMMANDS, |c, f| {
        command_tree(
            c,
            f,
            NodeChecks::Strict,
            commands::parser,
            commands::suggestions,
        )
    }),
    HookRow::play_packet_only(
        source::ENTITY_POSITION_SYNC,
        &[target::ROTATE_HEAD],
        |c, f| clientbound::position_sync(f.body, &mut c.out),
    ),
    HookRow::play_packet_only(source::MOVE_ENTITY_POS, &[], |c, f| {
        clientbound::relative_move(target::MOVE_ENTITY_POS, f.body, &mut c.out)
    }),
    HookRow::play_packet_only(source::MOVE_ENTITY_POS_ROT, &[], |c, f| {
        clientbound::relative_move(target::MOVE_ENTITY_POS_ROT, f.body, &mut c.out)
    }),
    HookRow::play(source::EXPLODE, |c, f| {
        clientbound::lossy(c, f, clientbound::explosion)
    }),
    HookRow::play(source::TRANSFER, |c, f| {
        configuration::transfer(c.session, target::TRANSFER, f.body, &mut c.out)
    }),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        clientbound::lossy(c, f, clientbound::particle)
    }),
    HookRow::play(source::AWARD_STATS, award_stats_round_trip),
    HookRow::play(source::DEBUG_BLOCK_VALUE, dropped),
    HookRow::play(source::DEBUG_CHUNK_VALUE, dropped),
    HookRow::play(source::DEBUG_ENTITY_VALUE, dropped),
    HookRow::play(source::DEBUG_EVENT, dropped),
    HookRow::play_entity_type(source::ADD_ENTITY, clientbound::add_entity_packet),
    HookRow::play(source::ADD_ENTITY_MOTION, |c, f| {
        clientbound::knockback(c.hop, c.session, f.body, &mut c.out)
    }),
    HookRow::play(source::OPEN_SCREEN, clientbound::open_screen),
    HookRow::play(source::CONTAINER_SET_CONTENT, clientbound::container),
    HookRow::play(source::CONTAINER_SET_SLOT, clientbound::container),
    HookRow::play(source::CONTAINER_SET_DATA, clientbound::container),
    HookRow::play(source::CONTAINER_CLOSE, clientbound::container),
    HookRow::play_entity_type(source::SET_ENTITY_DATA, |c, f| {
        clientbound::entity_data(c.hop, c.session, f.body, &mut c.out)
    }),
];

const UP: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        serverbound_v777::configuration_serverbound::SELECT_KNOWN_PACKS,
        no_known_packs,
    ),
    HookRow::play(upward::PLAYER_ACTION, serverbound::player_action),
    HookRow::play(upward::SET_CREATIVE_MODE_SLOT, |c, f| {
        creative_slot_packet(c, f, &stack::RULES)
    }),
    HookRow::play(upward::CONTAINER_CLICK, serverbound::container_click_packet),
];
