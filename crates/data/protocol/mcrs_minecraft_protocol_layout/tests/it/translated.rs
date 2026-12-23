use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use std::collections::BTreeMap;

use mcrs_minecraft_item_shape::SHAPES_776;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol_layout::{FlagWidth, Layout, LayoutError, Walker, When, layouts};
use mcrs_minecraft_protocol_translation_776::{HOP, State};
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx};

use crate::items::{MAGIC, be, capture, read_json, var_int};

const CARRIERS: [&str; 9] = [
    "container_set_content",
    "container_set_slot",
    "set_cursor_item",
    "set_player_inventory",
    "set_equipment",
    "set_entity_data",
    "recipe_book_add",
    "update_recipes",
    "update_advancements",
];

const STRING: Layout = Layout::String(32767);
const F32: Layout = Layout::Fixed(4);
const TEXT: Layout = Layout::Nbt;

static SLOT_DISPLAYS: [Layout; 11] = [
    Layout::Record(&[]),
    Layout::Record(&[]),
    Layout::Switch(&SLOT_DISPLAYS),
    Layout::Record(&[Layout::Switch(&SLOT_DISPLAYS), Layout::VarInt]),
    Layout::VarInt,
    Layout::Template,
    STRING,
    Layout::Record(&[
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Switch(&SLOT_DISPLAYS),
    ]),
    Layout::Record(&[
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Holder(&Layout::Undescribed("an inline trim pattern")),
    ]),
    Layout::Record(&[
        Layout::Switch(&SLOT_DISPLAYS),
        Layout::Switch(&SLOT_DISPLAYS),
    ]),
    Layout::List(&Layout::Switch(&SLOT_DISPLAYS)),
];

const SLOT: Layout = Layout::Switch(&SLOT_DISPLAYS);

const RECIPE_DISPLAY: Layout = Layout::Switch(&[
    Layout::Record(&[Layout::List(&SLOT), SLOT, SLOT]),
    Layout::Record(&[
        Layout::VarInt,
        Layout::VarInt,
        Layout::List(&SLOT),
        SLOT,
        SLOT,
    ]),
    Layout::Record(&[SLOT, SLOT, SLOT, SLOT, Layout::VarInt, F32]),
    Layout::Record(&[SLOT, SLOT, SLOT]),
    Layout::Record(&[SLOT, SLOT, SLOT, SLOT, SLOT]),
]);

const RECIPE_BOOK_ENTRY: Layout = Layout::Record(&[
    Layout::VarInt,
    RECIPE_DISPLAY,
    Layout::VarInt,
    Layout::VarInt,
    Layout::Optional(&Layout::List(&Layout::HolderSet)),
    Layout::Fixed(1),
]);

const ADVANCEMENT_DISPLAY: Layout = Layout::Record(&[
    TEXT,
    TEXT,
    Layout::Template,
    Layout::VarInt,
    Layout::Flags {
        width: FlagWidth::Int,
        fields: &[When::set(0x01, STRING)],
    },
    F32,
    F32,
]);

const ADVANCEMENT: Layout = Layout::Record(&[
    Layout::Optional(&STRING),
    Layout::Optional(&ADVANCEMENT_DISPLAY),
    Layout::List(&Layout::List(&STRING)),
    Layout::Bool,
]);

static PLAY_CLIENTBOUND_776: [(&str, Layout); 3] = [
    (
        "recipe_book_add",
        Layout::Record(&[Layout::List(&RECIPE_BOOK_ENTRY), Layout::Bool]),
    ),
    (
        "update_recipes",
        Layout::Record(&[
            Layout::List(&Layout::Record(&[STRING, Layout::List(&Layout::VarInt)])),
            Layout::List(&Layout::Record(&[Layout::HolderSet, SLOT])),
        ]),
    ),
    (
        "update_advancements",
        Layout::Record(&[
            Layout::Bool,
            Layout::List(&Layout::Record(&[STRING, ADVANCEMENT])),
            Layout::List(&STRING),
            Layout::List(&Layout::Record(&[
                STRING,
                Layout::List(&Layout::Record(&[
                    STRING,
                    Layout::Optional(&Layout::Fixed(8)),
                ])),
            ])),
            Layout::Bool,
        ]),
    ),
];

fn layout_776(name: &str, id: i32) -> Option<&'static Layout> {
    let own = PLAY_CLIENTBOUND_776
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, layout)| layout);
    own.or_else(|| {
        layouts(776)?
            .packet(ConnectionState::Game, PacketSide::Clientbound, id)
            .map(|described| &described.layout)
    })
}

fn records(buf: &[u8]) -> Vec<(i32, &[u8])> {
    let mut found = Vec::new();
    let mut rest = buf;
    while !rest.is_empty() {
        let (length, tail) = rest.split_at(4);
        let length = usize::try_from(be(length)).unwrap();
        let (mut packet, tail) = tail.split_at(length);
        let id = i32::try_from(var_int(&mut packet)).unwrap();
        found.push((id, packet));
        rest = tail;
    }
    found
}

#[test]
fn every_stack_carrying_packet_of_a_26_3_session_decodes_by_the_26_2_layout() {
    let hop = HopContext::new(Schema::of(777).unwrap(), Schema::of(776).unwrap()).unwrap();
    let mut state = SessionState::new(
        Settings::default(),
        Schema::of(777).unwrap(),
        Schema::of(776).unwrap(),
    )
    .unwrap();
    let mut hop_state = State::default();
    let source_names = read_json(777, "packets.json");
    let target_names = read_json(776, "packets.json");
    let bytes = capture(777);
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    let mut translated: BTreeMap<String, usize> = BTreeMap::new();
    let mut failures: BTreeMap<String, (usize, LayoutError)> = BTreeMap::new();
    while !rest.is_empty() {
        let (head, tail) = rest.split_at_checked(18).unwrap();
        let length = usize::try_from(be(&head[14..18])).unwrap();
        let (mut packet, tail) = tail.split_at_checked(length).unwrap();
        rest = tail;
        if head[8] != 1 || head[9] != 4 {
            continue;
        }
        let id = i32::try_from(var_int(&mut packet)).unwrap();
        let name = source_names["play/clientbound"][usize::try_from(id).unwrap()]
            .trim_start_matches("minecraft:")
            .to_owned();
        if !CARRIERS.contains(&name.as_str()) {
            continue;
        }
        let mut buf = Vec::new();
        let frame = Frame { id, body: packet };
        let (mut edits, mut rebuilt) = (Edits::default(), Vec::new());
        let out = Records {
            buf: &mut buf,
            edits: &mut edits,
        };
        let ctx = &mut Ctx::new(&hop, &mut state, &mut hop_state, out, &mut rebuilt);
        let result = rules::down(&HOP, ctx, Phase::Game, frame);
        assert!(matches!(result, Ok(Translated::Written)), "{name}");
        assert_eq!(state.counters.dropped, 0, "{name}");
        let written = records(&buf);
        assert_eq!(written.len(), 1, "{name}");
        for (target, body) in written {
            let target_name = target_names["play/clientbound"][usize::try_from(target).unwrap()]
                .trim_start_matches("minecraft:");
            assert_eq!(target_name, name);
            let layout = layout_776(&name, target).unwrap();
            match Walker::new(SHAPES_776, |_| {}).body(layout, body) {
                Ok(()) => *translated.entry(name.clone()).or_default() += 1,
                Err(error) => failures.entry(name.clone()).or_insert((0, error)).0 += 1,
            }
        }
    }
    assert_eq!(failures, BTreeMap::new());
    let seen: Vec<&str> = translated.keys().map(String::as_str).collect();
    assert_eq!(seen, {
        let mut all = CARRIERS.to_vec();
        all.sort_unstable();
        all
    });
}
