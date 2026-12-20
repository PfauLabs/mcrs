use mcrs_minecraft_protocol::PROTOCOL_26_1;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v775 as serverbound_v775;
use mcrs_minecraft_protocol_serverbound::packet_ids::v775::play_serverbound as upward;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    Handled, HookRow, Hooks, Hop, block_entity_data, decode_tags, dropped, no_after, no_before,
    no_claim, no_known_packs, registry_data, tags,
};

use crate::body;
use crate::body::HOVERS;
use crate::{chunk, clientbound, configuration, entity, login, serverbound, stack};

pub static HOP: Hop<()> = Hop {
    protocol: PROTOCOL_26_1,
    session: &[source::ENTITY_EVENT],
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

const _: () = assert!(HOP.unique(), "a key of the hop 775 table has two rules");

const DOWN: &[HookRow<()>] = &[
    HookRow::new(
        Phase::Login,
        clientbound_v776::login_clientbound::LOGIN_FINISHED,
        login::finished,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        |c, f| {
            c.session.dimensions.read_dimension_types(f.body)?;
            registry_data(
                c,
                f,
                configuration_target::REGISTRY_DATA,
                no_before,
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
    HookRow::play(source::LOGIN, clientbound::login),
    HookRow::play(source::RESPAWN, clientbound::respawn),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, |c, f| {
        chunk::level_chunk(c.hop, c.session, f.body, &mut c.out).map(|()| Handled::Done)
    }),
    HookRow::play(source::BLOCK_ENTITY_DATA, |c, f| {
        block_entity_data(
            c.hop,
            c.session,
            target::BLOCK_ENTITY_DATA,
            body::keys,
            f.body,
            &mut c.out,
        )
    }),
    HookRow::play(source::BLOCK_UPDATE, |c, f| {
        chunk::block_update(c.hop, &mut c.session.edits, f.body, &mut c.out).map(|()| Handled::Done)
    }),
    HookRow::play(source::SECTION_BLOCKS_UPDATE, |c, f| {
        chunk::section_blocks_update(c.hop, &mut c.session.edits, f.body, &mut c.out)
            .map(|()| Handled::Done)
    }),
    HookRow::play(source::BLOCK_EVENT, chunk::block_event),
    HookRow::play(source::LEVEL_EVENT, |c, f| {
        chunk::level_event(c.hop, &mut c.session.edits, f.body, &mut c.out).map(|()| Handled::Done)
    }),
    HookRow::play(source::EXPLODE, clientbound::explode),
    HookRow::play(source::SET_PLAYER_TEAM, clientbound::player_team),
    HookRow::play(source::UPDATE_ATTRIBUTES, clientbound::update_attributes),
    HookRow::play(source::AWARD_STATS, clientbound::award_stats),
    HookRow::play(source::COMMANDS, clientbound::commands),
    HookRow::play(source::ADD_ENTITY, clientbound::add_entity_packet),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::ENTITY_EVENT, entity::entity_event),
    HookRow::play(source::LEVEL_PARTICLES, clientbound::level_particles),
    HookRow::play(source::DEBUG_BLOCK_VALUE, dropped),
    HookRow::play(source::DEBUG_CHUNK_VALUE, dropped),
    HookRow::play(source::DEBUG_ENTITY_VALUE, dropped),
    HookRow::play(source::DEBUG_EVENT, dropped),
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
];

const UP: &[HookRow<()>] = &[
    HookRow::new(
        Phase::Configuration,
        serverbound_v775::configuration_serverbound::SELECT_KNOWN_PACKS,
        no_known_packs,
    ),
    HookRow::play(upward::SPECTATE_ENTITY, serverbound::spectate),
    HookRow::play(upward::CONTAINER_CLICK, serverbound::container_click_packet),
    HookRow::play(
        upward::DEBUG_SUBSCRIPTION_REQUEST,
        serverbound::debug_subscriptions,
    ),
    HookRow::play(upward::SET_CREATIVE_MODE_SLOT, stack::creative_slot_packet),
];
