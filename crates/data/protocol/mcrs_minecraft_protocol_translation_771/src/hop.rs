use mcrs_minecraft_protocol::PROTOCOL_1_21_6;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::configuration_serverbound as older_configuration;
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    Handled, HookRow, Hooks, Hop, block_entity_data, no_known_packs,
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
        configuration::registry_data_packet,
    ),
    HookRow::new(
        Phase::Configuration,
        configuration_source::UPDATE_TAGS,
        |c, f| configuration::tags_packet(c, configuration_target::UPDATE_TAGS, f.body),
    ),
    HookRow::play(source::UPDATE_TAGS, |c, f| {
        configuration::tags_packet(c, target::UPDATE_TAGS, f.body)
    }),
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
        .map(|()| Handled::Done)
    }),
    HookRow::play(source::EXPLODE, clientbound::explode),
    HookRow::play(source::AWARD_STATS, clientbound::award_stats),
    HookRow::play(source::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(source::LEVEL_PARTICLES, clientbound::level_particles),
    HookRow::play(source::SOUND, clientbound::sound),
    HookRow::play(source::SOUND_ENTITY, clientbound::sound_entity),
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
