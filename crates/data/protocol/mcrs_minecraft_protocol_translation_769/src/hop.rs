use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::configuration_clientbound as newer_configuration;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as newer;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::configuration_serverbound as older_configuration;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, advancements_packet, bare_creative_slot_packet, no_known_packs,
    update_tags,
};

use crate::body::HOVERS;
use crate::configuration;
use crate::stack::{RULES, advancements_tail};
use crate::state::State;

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_1_21_4,
    session: &[],
    hovers: &HOVERS,
    stacks: &RULES,
    down: Hooks {
        phases: &[],
        packets: DOWN,
    },
    up: Hooks {
        phases: &[],
        packets: UP,
    },
};

const _: () = assert!(HOP.unique(), "a key of the hop 769 table has two rules");

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        newer_configuration::REGISTRY_DATA,
        configuration::registry,
    ),
    HookRow::new(
        Phase::Configuration,
        newer_configuration::UPDATE_TAGS,
        |c, f| update_tags(c, f, &configuration::ADDED_TAGS),
    ),
    HookRow::play(newer::UPDATE_TAGS, |c, f| {
        update_tags(c, f, &configuration::ADDED_TAGS)
    }),
    HookRow::play(newer::UPDATE_ADVANCEMENTS, |c, f| {
        advancements_packet(c, f, &RULES, advancements_tail)
    }),
];

const UP: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        older_configuration::SELECT_KNOWN_PACKS,
        no_known_packs,
    ),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, |c, f| {
        bare_creative_slot_packet(c, f, &RULES)
    }),
];
