use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as newer;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::play_serverbound as older;
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, advancements_packet, bare_creative_slot_packet,
};

use crate::body::HOVERS;
use crate::stack::{RULES, advancements_tail};

pub static HOP: Hop<()> = Hop {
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

const DOWN: &[HookRow<()>] = &[HookRow::play(newer::UPDATE_ADVANCEMENTS, |c, f| {
    advancements_packet(c, f, &RULES, advancements_tail)
})];

const UP: &[HookRow<()>] = &[HookRow::play(older::SET_CREATIVE_MODE_SLOT, |c, f| {
    bare_creative_slot_packet(c, f, &RULES)
})];
