use mcrs_minecraft_protocol::PROTOCOL_26_2;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776::play_serverbound as upward;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, PhaseHook, decode_tags, dropped, no_after, registry_data, tags,
};

use crate::body::HOVERS;
use crate::state::State;
use crate::{chunk, clientbound, commands, configuration, entity, particle, serverbound, stack};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_26_2,
    session: SESSION,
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
                &[],
                configuration::claim,
                no_after,
            )
        },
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
    HookRow::play(
        source::SECTION_BLOCKS_UPDATE,
        clientbound::section_blocks_update,
    ),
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
        let packet = decode_tags(f.body)?;
        tags(
            c,
            target::UPDATE_TAGS,
            packet,
            &[],
            configuration::claim,
            no_after,
        )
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
