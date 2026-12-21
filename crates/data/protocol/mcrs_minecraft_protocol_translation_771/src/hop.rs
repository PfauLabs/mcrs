use mcrs_minecraft_protocol::PROTOCOL_1_21_6;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::configuration_serverbound as older_configuration;
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::play_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v772::play_serverbound as newer_serverbound;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    Handled, HookRow, Hooks, Hop, OptionsLoss, award_stats_merged, block_entity_data,
    container_click, creative_slot_packet, decode_tags, explode, level_particles, map_particle,
    no_before, no_claim, no_known_packs, registry_data, tags,
};

use crate::body;
use crate::body::HOVERS;
use crate::{chunk, clientbound, configuration, entity, stack};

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
        |c, f| registry_data(c, f, no_before, configuration::entry),
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| tags(c, decode_tags(f.body)?, &[], no_claim),
    ),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        tags(c, decode_tags(f.body)?, &[], no_claim)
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
    HookRow::play(source::EXPLODE, |c, f| {
        explode(c, f, clientbound::explosion)
    }),
    HookRow::play(source::AWARD_STATS, award_stats_merged),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::LEVEL_PARTICLES, |c, f| {
        level_particles(c, f, |stacks, e| {
            map_particle(stacks, e, stack::down, OptionsLoss::Counted)
        })
    }),
];

const UP: &[HookRow<()>] = &[
    HookRow::new(
        Phase::Configuration,
        older_configuration::SELECT_KNOWN_PACKS,
        no_known_packs,
    ),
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
