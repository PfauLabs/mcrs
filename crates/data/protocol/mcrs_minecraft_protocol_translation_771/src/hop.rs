use mcrs_minecraft_protocol::PROTOCOL_1_21_6;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::configuration_serverbound as older_configuration;
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    Handled, HookRow, Hooks, Hop, block_entity_data, decode_tags, no_after, no_before, no_claim,
    no_known_packs, registry_data, tags,
};

use crate::body;
use crate::body::HOVERS;
use crate::{chunk, clientbound, configuration, entity, serverbound, stack};

pub static HOP: Hop<()> = Hop {
    protocol: PROTOCOL_1_21_6,
    session: &[],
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

const _: () = assert!(HOP.unique(), "a key of the hop 771 table has two rules");

const DOWN: &[HookRow<()>] = &[
    HookRow::new(
        Phase::Configuration,
        configuration_source::REGISTRY_DATA,
        |c, f| {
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
                &[],
                no_claim,
                no_after,
            )
        },
    ),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        let packet = decode_tags(f.body)?;
        tags(c, target::UPDATE_TAGS, packet, &[], no_claim, no_after)
    }),
    HookRow::play(source::LEVEL_CHUNK_WITH_LIGHT, |c, f| {
        chunk::level_chunk(c.hop, c.session, f.body, &mut c.out).map(Handled::edited)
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
    HookRow::play(source::EXPLODE, clientbound::explode),
    HookRow::play(source::AWARD_STATS, clientbound::award_stats),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::LEVEL_PARTICLES, clientbound::level_particles),
];

const UP: &[HookRow<()>] = &[
    HookRow::new(
        Phase::Configuration,
        older_configuration::SELECT_KNOWN_PACKS,
        no_known_packs,
    ),
    HookRow::play(older::CONTAINER_CLICK, serverbound::container_click_packet),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, stack::creative_slot_packet),
];
