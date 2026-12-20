use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777::play_serverbound as upward;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::Handled;
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, PhaseHook, decode_tags, dropped, no_claim, no_known_packs, tags,
};

use crate::configuration::HOVERS;
use crate::state::State;
use crate::{chunk, clientbound, commands, configuration, serverbound, stack};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_26_3,
    session: SESSION,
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

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        |c, f| {
            chunk::configure(&mut c.session.dimensions, f.body)?;
            configuration::registry_data(c, f.body).map(|()| Handled::Done)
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
                &[],
                no_claim,
                configuration::derive,
            )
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
    HookRow::play(source::SECTION_BLOCKS_UPDATE, chunk::section_blocks_update),
    HookRow::play(source::LEVEL_EVENT, chunk::level_event_packet),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        let packet = decode_tags(f.body)?;
        tags(
            c,
            target::UPDATE_TAGS,
            packet,
            &[],
            no_claim,
            configuration::derive,
        )
    }),
    HookRow::play(source::COMMANDS, |c, f| {
        commands::down(c.hop, c.session, f.body, &mut c.out).map(|()| Handled::Done)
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
        serverbound_v777::configuration_serverbound::SELECT_KNOWN_PACKS,
        no_known_packs,
    ),
    HookRow::play(upward::PLAYER_ACTION, serverbound::player_action),
    HookRow::play(
        upward::SET_CREATIVE_MODE_SLOT,
        serverbound::creative_slot_packet,
    ),
    HookRow::play(upward::CONTAINER_CLICK, serverbound::container_click_packet),
];
