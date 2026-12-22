use mcrs_minecraft_protocol::PROTOCOL_1_21_5;
use mcrs_minecraft_protocol_serverbound::packet_ids::v770::play_serverbound as older;
use mcrs_minecraft_protocol_translation_rules::{
    HookRow, Hooks, Hop, container_click, creative_slot_packet,
};

use crate::body::HOVERS;
use crate::stack;

pub static HOP: Hop<()> = Hop {
    protocol: PROTOCOL_1_21_5,
    session: &[],
    hovers: &HOVERS,
    stacks: &stack::RULES,
    down: Hooks {
        phases: &[],
        packets: &[],
    },
    up: Hooks {
        phases: &[],
        packets: UP,
    },
};

const _: () = assert!(HOP.unique(), "a key of the hop 770 table has two rules");

const UP: &[HookRow<()>] = &[
    HookRow::play(older::CONTAINER_CLICK, container_click),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, |c, f| {
        creative_slot_packet(c, f, &stack::RULES)
    }),
];
