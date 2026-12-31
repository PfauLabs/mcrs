use crate::components::{newer_id, older_id};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::nbt::Budget;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_layout::layouts;
use std::collections::BTreeMap;

use crate::driver::{down, up};
use mcrs_minecraft_item_shape::{SHAPES_775, SHAPES_776, ShapeTable};
use mcrs_minecraft_item_stack_wire::{add_lengths, strip_lengths};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_layout::{FlagWidth, Layout, Walker, When};
use mcrs_minecraft_protocol_serverbound::packet_ids::v775 as serverbound_v775;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Frame, HopContext, Phase, Records, Schema, SessionState, Settings, TranslateError,
};
use mcrs_minecraft_snbt::parse_tag;

use crate::capture::{Record, capture, packets, split};

const MAGIC: &[u8] = b"MCRSCAP\x01";
const HEADER: usize = 18;
const PLAY: u8 = 4;
const CLIENTBOUND: u8 = 1;
const KEY: Layout = Layout::String(32767);
const SLOT_DISPLAY_TYPES: usize = 11;
const ADVANCEMENT_DISPLAY: Layout = Layout::Record(&[
    Layout::Nbt,
    Layout::Nbt,
    Layout::Template,
    Layout::VarInt,
    Layout::Flags {
        width: FlagWidth::Int,
        fields: &[When::set(0x01, KEY)],
    },
    Layout::Fixed(8),
]);
const UPDATE_ADVANCEMENTS: Layout = Layout::Record(&[
    Layout::Bool,
    Layout::List(&Layout::Record(&[
        KEY,
        Layout::Optional(&KEY),
        Layout::Optional(&ADVANCEMENT_DISPLAY),
        Layout::List(&Layout::List(&KEY)),
        Layout::Bool,
    ])),
    Layout::List(&KEY),
    Layout::List(&Layout::Record(&[
        KEY,
        Layout::List(&Layout::Record(&[KEY, Layout::Optional(&Layout::Fixed(8))])),
    ])),
    Layout::Bool,
]);
const SONGS: &str = "minecraft:jukebox_song";
const BOUNCE: &str = "minecraft:bounce";

fn hop() -> HopContext {
    HopContext::new(Schema::of(776).unwrap(), Schema::of(775).unwrap()).unwrap()
}

fn root() -> String {
    std::fs::canonicalize("../../../..")
        .unwrap()
        .display()
        .to_string()
}

fn assets<T: serde::de::DeserializeOwned>(protocol: i32, file: &str) -> T {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/{file}",
        root()
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    let registries: BTreeMap<String, Vec<String>> = assets(protocol, "registries.json");
    let at = registries[registry].iter().position(|other| other == key);
    i32::try_from(at.unwrap()).unwrap()
}

pub(crate) fn item(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:item", key)
}

fn var(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

fn text(value: &str) -> Vec<u8> {
    [
        var(i32::try_from(value.len()).unwrap()),
        value.as_bytes().to_vec(),
    ]
    .concat()
}

pub(crate) fn stack_of(item: i32, added: &[(u16, Vec<u8>)], removed: &[u16]) -> Vec<u8> {
    [var(1), var(item), patch(added, removed)].concat()
}

fn nested_stack_of(item: i32, added: &[(u16, Vec<u8>)]) -> Vec<u8> {
    [var(item), var(1), patch(added, &[])].concat()
}

fn patch(added: &[(u16, Vec<u8>)], removed: &[u16]) -> Vec<u8> {
    let mut out = [
        var(added.len().try_into().unwrap()),
        var(removed.len().try_into().unwrap()),
    ]
    .concat();
    for (kind, value) in added {
        out.extend(var(i32::from(*kind)));
        out.extend(value);
    }
    for kind in removed {
        out.extend(var(i32::from(*kind)));
    }
    out
}

pub(crate) fn typed_nbt(protocol: i32, kind: &str, fields: Vec<(&str, NbtTag)>) -> Vec<u8> {
    let compound = NbtCompound {
        child_tags: fields
            .into_iter()
            .map(|(key, tag)| (key.to_owned(), tag))
            .collect(),
    };
    let mut out = var(id(protocol, "minecraft:block_entity_type", kind));
    compound.encode(&mut out).unwrap();
    out
}

type Entry = fn(
    &HopContext,
    &mut SessionState,
    Phase,
    Frame<'_>,
    &mut Records<'_>,
) -> Result<Translated, TranslateError>;

struct Carrier {
    entry: Entry,
    id: i32,
    head: &'static [u8],
    counter: fn(&Counters) -> u64,
}

const CURSOR: Carrier = Carrier {
    entry: down,
    id: clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
    head: &[],
    counter: |counters| counters.degraded,
};

const CREATIVE_SLOT: Carrier = Carrier {
    entry: up,
    id: serverbound_v775::play_serverbound::SET_CREATIVE_MODE_SLOT,
    head: &[0, 0],
    counter: |counters| counters.pruned,
};

fn run(
    hop: &HopContext,
    carrier: &Carrier,
    input: &[u8],
) -> (Result<Vec<u8>, TranslateError>, u64) {
    let mut state = SessionState::new(Settings::default());
    let creative = carrier.id == serverbound_v775::play_serverbound::SET_CREATIVE_MODE_SLOT;
    let body = [carrier.head, input].concat();
    let body = if creative {
        lengthed(&SHAPES_775, &body)
    } else {
        body
    };
    let mut buf = Vec::new();
    let frame = Frame {
        id: carrier.id,
        body: &body,
    };
    let translated = (carrier.entry)(
        hop,
        &mut state,
        Phase::Game,
        frame,
        &mut Records {
            buf: &mut buf,
            edits: &mut Edits::default(),
        },
    );
    let written = translated.map(|translated| {
        let body = match translated {
            Translated::Written => {
                let [(_, body)] = packets(&buf).try_into().unwrap();
                body
            }
            Translated::Unchanged => body,
        };
        let body = if creative { unlengthed(&body) } else { body };
        body.strip_prefix(carrier.head).unwrap().to_vec()
    });
    (written, (carrier.counter)(&state.counters))
}

fn stack_down(input: &[u8]) -> (Vec<u8>, u64) {
    let (out, dropped) = run(&hop(), &CURSOR, input);
    (out.unwrap(), dropped)
}

fn stack_up(input: &[u8]) -> (Result<Vec<u8>, TranslateError>, u64) {
    run(&hop(), &CREATIVE_SLOT, input)
}

fn modifier(attribute: i32) -> Vec<u8> {
    [
        var(attribute),
        text("minecraft:test"),
        1f64.to_be_bytes().to_vec(),
        var(0),
        var(0),
        var(0),
    ]
    .concat()
}

#[test]
fn the_26_2_only_components_and_attributes_leave_a_stack_going_down() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let attribute = |protocol, key: &str| id(protocol, "minecraft:attribute", key);
    let size = |kind| (kind, var(16));
    let modifiers = |protocol, keys: &[&str]| {
        let mut list = var(keys.len().try_into().unwrap());
        for key in keys {
            list.extend(modifier(attribute(protocol, key)));
        }
        list
    };
    let content = (
        newer_id(DataComponentType::SulfurCubeContent),
        nested_stack_of(apple(776), &[]),
    );
    let source = stack_of(
        apple(776),
        &[
            content,
            (
                newer_id(DataComponentType::AttributeModifiers),
                modifiers(776, &["minecraft:bounciness", "minecraft:armor"]),
            ),
            size(newer_id(DataComponentType::MaxStackSize)),
        ],
        &[newer_id(DataComponentType::SulfurCubeContent)],
    );
    let expected = stack_of(
        apple(775),
        &[
            (
                older_id(DataComponentType::AttributeModifiers),
                modifiers(775, &["minecraft:armor"]),
            ),
            size(older_id(DataComponentType::MaxStackSize)),
        ],
        &[],
    );
    assert_eq!(stack_down(&source), (expected, 2));
}

#[test]
fn each_26_2_only_value_of_a_block_predicate_and_of_a_patch_is_removed_and_counted() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let sulfur = newer_id(DataComponentType::SulfurCubeContent);
    let can_break = |protocol| match protocol {
        776 => newer_id(DataComponentType::CanBreak),
        _ => older_id(DataComponentType::CanBreak),
    };
    let predicate = |protocol, exact: &[Vec<u8>], partial: &[Vec<u8>]| {
        let value = [
            var(1),
            vec![0, 0, 0],
            var(exact.len().try_into().unwrap()),
            exact.concat(),
            var(partial.len().try_into().unwrap()),
            partial.concat(),
        ]
        .concat();
        stack_of(apple(protocol), &[(can_break(protocol), value)], &[])
    };
    let exact = [var(i32::from(sulfur)), nested_stack_of(apple(776), &[])].concat();
    let presence = [vec![0], var(i32::from(sulfur)), vec![10, 0]].concat();
    let attributes = |keys: &str| {
        let value = parse_tag(&format!(
            "{{modifiers: {{contains: [{{attribute: {keys}}}]}}}}"
        ))
        .unwrap();
        let kind = id(
            776,
            "minecraft:data_component_predicate_type",
            "minecraft:attribute_modifiers",
        );
        let mut partial = [vec![1], var(kind)].concat();
        value.encode(&mut partial).unwrap();
        partial
    };
    let named_sulfur = typed_nbt(
        776,
        "minecraft:chest",
        vec![("id", NbtTag::String("minecraft:potent_sulfur".to_owned()))],
    );
    let cases = [
        (predicate(776, &[exact], &[]), predicate(775, &[], &[]), 1),
        (
            predicate(776, &[], &[presence]),
            predicate(775, &[], &[]),
            1,
        ),
        (
            predicate(
                776,
                &[],
                &[attributes(r#"["minecraft:bounciness", "minecraft:armor"]"#)],
            ),
            predicate(775, &[], &[attributes(r#"["minecraft:armor"]"#)]),
            1,
        ),
        (
            stack_of(apple(776), &[], &[sulfur]),
            stack_of(apple(775), &[], &[]),
            0,
        ),
        (
            stack_of(
                apple(776),
                &[(newer_id(DataComponentType::BlockEntityData), named_sulfur)],
                &[],
            ),
            stack_of(apple(775), &[], &[]),
            1,
        ),
    ];
    for (source, expected, dropped) in cases {
        assert_eq!(stack_down(&source), (expected, dropped));
    }
}

#[test]
fn a_nested_potent_sulfur_block_entity_is_removed_and_counted_and_its_removal_stays() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let sulfur = typed_nbt(
        776,
        "minecraft:potent_sulfur",
        vec![("id", NbtTag::String("minecraft:potent_sulfur".to_owned()))],
    );
    let inner = |protocol, values: &[(u16, Vec<u8>)]| {
        [var(1), nested_stack_of(apple(protocol), values)].concat()
    };
    let size = (newer_id(DataComponentType::MaxStackSize), var(16));
    let source = stack_of(
        apple(776),
        &[(
            newer_id(DataComponentType::BundleContents),
            inner(
                776,
                &[
                    (newer_id(DataComponentType::BlockEntityData), sulfur),
                    size.clone(),
                ],
            ),
        )],
        &[newer_id(DataComponentType::BlockEntityData)],
    );
    let expected = stack_of(
        apple(775),
        &[(
            older_id(DataComponentType::BundleContents),
            inner(775, &[size]),
        )],
        &[older_id(DataComponentType::BlockEntityData)],
    );
    let (out, dropped) = stack_down(&source);
    assert_eq!((&out, dropped), (&expected, 1));
    Walker::new(SHAPES_775, |_| {})
        .body(&Layout::Stack, &out)
        .unwrap();
}

#[test]
fn a_bed_block_entity_is_removed_going_up_and_too_many_projectiles_fail() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let size = |kind| (kind, var(16));
    let bed = typed_nbt(775, "minecraft:bed", vec![]);
    let (out, dropped) = stack_up(&stack_of(
        apple(775),
        &[
            (older_id(DataComponentType::BlockEntityData), bed),
            size(older_id(DataComponentType::MaxStackSize)),
        ],
        &[],
    ));
    assert_eq!(
        (out.unwrap(), dropped),
        (
            stack_of(
                apple(776),
                &[size(newer_id(DataComponentType::MaxStackSize))],
                &[]
            ),
            1
        )
    );

    let projectile = nested_stack_of(apple(775), &[]);
    let projectiles = |count: i32| {
        let mut list = var(count);
        for _ in 0..count {
            list.extend(&projectile);
        }
        stack_of(
            apple(775),
            &[(older_id(DataComponentType::ChargedProjectiles), list)],
            &[],
        )
    };
    assert!(stack_up(&projectiles(1024)).0.is_ok());
    assert!(matches!(
        stack_up(&projectiles(1025)).0,
        Err(TranslateError::Malformed(_))
    ));
}

#[derive(Default)]
struct Found {
    stacks: Vec<Vec<u8>>,
    templates: usize,
    undescribed: usize,
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> &'a [u8] {
    let (head, rest) = input.split_at_checked(count).unwrap();
    *input = rest;
    head
}

fn var_int(input: &mut &[u8]) -> i32 {
    let mut value = 0u32;
    for shift in (0..35).step_by(7) {
        let byte = take(input, 1)[0];
        value |= u32::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            break;
        }
    }
    i32::from_ne_bytes(value.to_ne_bytes())
}

fn length(input: &mut &[u8]) -> usize {
    usize::try_from(var_int(input)).unwrap()
}

fn locate<F: FnMut(u16)>(
    walker: &mut Walker<'_, F>,
    layout: &Layout,
    input: &mut &[u8],
    found: &mut Found,
) {
    match layout {
        Layout::Stack => {
            let start = *input;
            walker.walk(layout, input).unwrap();
            found
                .stacks
                .push(start[..start.len() - input.len()].to_vec());
        }
        Layout::Template => {
            walker.walk(layout, input).unwrap();
            found.templates += 1;
        }
        Layout::Optional(item) => {
            if take(input, 1)[0] == 1 {
                locate(walker, item, input, found);
            }
        }
        Layout::List(item) => {
            for _ in 0..length(input) {
                locate(walker, item, input, found);
            }
        }
        Layout::Repeat(count, item) => {
            for _ in 0..*count {
                locate(walker, item, input, found);
            }
        }
        Layout::Record(fields) => {
            for field in *fields {
                locate(walker, field, input, found);
            }
        }
        Layout::Holder(inline) => {
            if var_int(input) == 0 {
                locate(walker, inline, input, found);
            }
        }
        Layout::Switch(cases) => match &cases[length(input)] {
            Layout::HolderSet if cases.len() == SLOT_DISPLAY_TYPES => {
                walker.walk(&KEY, input).unwrap();
            }
            case => locate(walker, case, input, found),
        },
        Layout::Flags { .. }
        | Layout::Masked { .. }
        | Layout::Terminated { .. }
        | Layout::Continued(_)
        | Layout::Counted { .. }
        | Layout::Sized(_)
        | Layout::UntilEnd(_) => locate_framed(walker, layout, input, found),
        leaf => walker.walk(leaf, input).unwrap(),
    }
}

fn locate_framed<F: FnMut(u16)>(
    walker: &mut Walker<'_, F>,
    layout: &Layout,
    input: &mut &[u8],
    found: &mut Found,
) {
    match layout {
        Layout::Flags { width, fields } => {
            let flags = match width {
                FlagWidth::Byte => u32::from(take(input, 1)[0]),
                FlagWidth::Int => u32::from_be_bytes(take(input, 4).try_into().unwrap()),
            };
            for field in fields
                .iter()
                .filter(|field| flags & field.mask == field.value)
            {
                locate(walker, &field.layout, input, found);
            }
        }
        Layout::Masked { bits, head, fields } => {
            let mask = take(input, (usize::from(*bits) + 7) >> 3).to_vec();
            for _ in 0..length(input) {
                locate(walker, head, input, found);
                for (index, field) in fields.iter().enumerate() {
                    if mask[index / 8] & (1 << (index % 8)) != 0 {
                        locate(walker, field, input, found);
                    }
                }
            }
        }
        Layout::Terminated { end, item } => {
            while take(input, 1)[0] != *end {
                locate(walker, item, input, found);
            }
        }
        Layout::Continued(item) => loop {
            let head = take(input, 1)[0];
            locate(walker, item, input, found);
            if head & 0x80 == 0 {
                break;
            }
        },
        Layout::Counted {
            shift,
            none,
            head,
            item,
        } => {
            let count = u32::from_ne_bytes(var_int(input).to_ne_bytes()) >> shift;
            if count == 0 {
                locate(walker, none, input, found);
            } else {
                locate(walker, head, input, found);
                for _ in 0..count {
                    locate(walker, item, input, found);
                }
            }
        }
        Layout::Sized(inner) => {
            let count = length(input);
            let mut region = take(input, count);
            locate(walker, inner, &mut region, found);
            assert!(region.is_empty());
        }
        Layout::UntilEnd(item) => {
            while !input.is_empty() {
                locate(walker, item, input, found);
            }
        }
        other => panic!("{other:?} is not a framed layout"),
    }
}

fn play_clientbound(file: &str) -> Vec<(i32, Vec<u8>)> {
    let path = format!(
        "{}/tests/fixtures/{file}",
        std::path::Path::new(".").display()
    );
    let bytes = std::fs::read(path).unwrap();
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    let mut packets = Vec::new();
    while !rest.is_empty() {
        let (head, tail) = rest.split_at_checked(HEADER).unwrap();
        let length = usize::try_from(u32::from_be_bytes(head[14..18].try_into().unwrap()));
        let (packet, tail) = tail.split_at_checked(length.unwrap()).unwrap();
        rest = tail;
        if head[8] == CLIENTBOUND && head[9] == PLAY {
            packets.push(split(packet));
        }
    }
    packets
}

fn locate_packet(protocol: i32, id: i32, mut body: &[u8], found: &mut Found) {
    let table = "play/clientbound";
    let names: BTreeMap<String, Vec<String>> = assets(protocol, "packets.json");
    let name = names[table][usize::try_from(id).unwrap()].trim_start_matches("minecraft:");
    let layout = match name {
        "update_advancements" => Some(&UPDATE_ADVANCEMENTS),
        _ => layouts(protocol)
            .unwrap()
            .packet(ConnectionState::Game, PacketSide::Clientbound, id)
            .map(|described| &described.layout),
    };
    let Some(layout) = layout else {
        found.undescribed += 1;
        return;
    };
    locate(
        &mut Walker::new(SHAPES_775, |_| {}),
        layout,
        &mut body,
        found,
    );
    assert!(body.is_empty(), "{name}");
}

#[test]
fn every_stack_of_a_26_2_session_goes_down_and_every_stack_of_a_26_1_session_goes_up() {
    let hop = hop();
    let mut state = SessionState::new(Settings::default());
    let mut down_found = Found::default();
    let captured = play_clientbound("776-items.cap");
    for (id, body) in &captured {
        let mut buf = Vec::new();
        let frame = Frame { id: *id, body };
        let translated = down(
            &hop,
            &mut state,
            Phase::Game,
            frame,
            &mut Records {
                buf: &mut buf,
                edits: &mut Edits::default(),
            },
        )
        .unwrap();
        assert!(matches!(translated, Translated::Written), "packet {id}");
        for (id, body) in packets(&buf) {
            locate_packet(775, id, &body, &mut down_found);
        }
    }
    assert!(down_found.stacks.len() > 200);
    assert!(down_found.templates > 300);

    let mut up_found = Found::default();
    for (id, body) in play_clientbound("775-items.cap") {
        locate_packet(775, id, &body, &mut up_found);
    }
    assert!(up_found.stacks.len() > 200);
    let mut walker = Walker::new(SHAPES_776, |_| {});
    for source in &up_found.stacks {
        let (out, dropped) = run(&hop, &CREATIVE_SLOT, source);
        walker.body(&Layout::Stack, &out.unwrap()).unwrap();
        assert_eq!(dropped, 0);
    }
    println!(
        "down {} packets ({} without a layout) with {} stacks and {} templates, up {} stacks",
        captured.len(),
        down_found.undescribed,
        down_found.stacks.len(),
        down_found.templates,
        up_found.stacks.len()
    );
}

fn translate(
    hop: &HopContext,
    state: &mut SessionState,
    phase: Phase,
    id: i32,
    body: &[u8],
) -> Vec<(i32, Vec<u8>)> {
    let mut buf = Vec::new();
    let frame = Frame { id, body };
    match down(
        hop,
        state,
        phase,
        frame,
        &mut Records {
            buf: &mut buf,
            edits: &mut Edits::default(),
        },
    )
    .unwrap()
    {
        Translated::Unchanged => vec![(id, body.to_vec())],
        Translated::Written => packets(&buf),
    }
}

fn configured() -> (HopContext, SessionState, i32) {
    let hop = hop();
    let mut state = SessionState::new(Settings::default());
    let mut song = None;
    for Record { phase, id, body } in capture(776) {
        for (id, mut body) in translate(&hop, &mut state, phase, id, &body)
            .iter()
            .map(|(id, body)| (*id, body.as_slice()))
        {
            if phase != Phase::Configuration
                || id != clientbound_v775::configuration_clientbound::REGISTRY_DATA
            {
                continue;
            }
            let packet = ClientboundRegistryData::decode(&mut body).unwrap();
            if packet.registry == SONGS {
                song = packet.entries.iter().position(|entry| entry.id == BOUNCE);
            }
        }
    }
    let song = i32::try_from(song.unwrap()).unwrap();
    (hop, state, song)
}

fn bounce(hop: &HopContext) -> (i32, i32) {
    let disc = item(776, "minecraft:music_disc_bounce");
    let substitute = hop.down.item.get(u32::try_from(disc).unwrap()).unwrap();
    (disc, i32::try_from(substitute).unwrap())
}

fn bundle(disc: i32, added: &[(u16, Vec<u8>)]) -> Vec<u8> {
    [var(1), nested_stack_of(disc, added)].concat()
}

#[test]
fn a_bounce_disc_names_the_bounce_song_by_its_place_in_the_sent_registry() {
    let (hop, mut state, song) = configured();
    let (disc, substitute) = bounce(&hop);
    let slot = |stack: Vec<u8>| [var(0), var(1), 5i16.to_be_bytes().to_vec(), stack].concat();
    let source = slot(stack_of(disc, &[], &[]));
    let expected = slot(stack_of(
        substitute,
        &[(older_id(DataComponentType::JukeboxPlayable), var(song + 1))],
        &[],
    ));
    assert_eq!(
        translate(
            &hop,
            &mut state,
            Phase::Game,
            clientbound_v776::play_clientbound::CONTAINER_SET_SLOT,
            &source
        ),
        vec![(
            clientbound_v775::play_clientbound::CONTAINER_SET_SLOT,
            expected
        )]
    );

    let playable = [(older_id(DataComponentType::JukeboxPlayable), var(song + 1))];
    let container = |disc, added: &[(u16, Vec<u8>)]| {
        [var(2), vec![0], vec![1], nested_stack_of(disc, added)].concat()
    };
    let cases = [
        (
            newer_id(DataComponentType::BundleContents),
            older_id(DataComponentType::BundleContents),
            bundle(disc, &[]),
            bundle(substitute, &playable),
        ),
        (
            newer_id(DataComponentType::Container),
            older_id(DataComponentType::Container),
            container(disc, &[]),
            container(substitute, &playable),
        ),
        (
            newer_id(DataComponentType::UseRemainder),
            older_id(DataComponentType::UseRemainder),
            nested_stack_of(disc, &[]),
            nested_stack_of(substitute, &playable),
        ),
    ];
    let holder = |protocol, kind, value| {
        slot(stack_of(
            item(protocol, "minecraft:bundle"),
            &[(kind, value)],
            &[],
        ))
    };
    for (source_kind, target_kind, source, expected) in cases {
        assert_eq!(
            translate(
                &hop,
                &mut state,
                Phase::Game,
                clientbound_v776::play_clientbound::CONTAINER_SET_SLOT,
                &holder(776, source_kind, source)
            ),
            vec![(
                clientbound_v775::play_clientbound::CONTAINER_SET_SLOT,
                holder(775, target_kind, expected)
            )],
            "{target_kind}"
        );
    }
}

#[test]
fn a_stack_in_an_entry_of_a_trade_cost_gets_its_default_patch_and_the_cost_gets_none() {
    let (hop, mut state, song) = configured();
    let (disc, substitute) = bounce(&hop);
    let playable = [(older_id(DataComponentType::JukeboxPlayable), var(song + 1))];
    let apple = |protocol| item(protocol, "minecraft:apple");
    let cost = |protocol, kind: u16, disc, added: &[(u16, Vec<u8>)]| {
        offers(
            disc,
            apple(protocol),
            &[[var(i32::from(kind)), bundle(disc, added)].concat()],
        )
    };
    assert_eq!(
        translate(
            &hop,
            &mut state,
            Phase::Game,
            clientbound_v776::play_clientbound::MERCHANT_OFFERS,
            &cost(776, newer_id(DataComponentType::BundleContents), disc, &[])
        ),
        vec![(
            clientbound_v775::play_clientbound::MERCHANT_OFFERS,
            cost(
                775,
                older_id(DataComponentType::BundleContents),
                substitute,
                &playable
            )
        )]
    );
}

#[test]
fn the_trade_list_of_a_26_2_session_takes_the_bytes_of_the_26_1_session() {
    let hop = hop();
    let mut state = SessionState::new(Settings::default());
    let find = |file, id| {
        play_clientbound(file)
            .into_iter()
            .find(|(other, _)| *other == id)
            .unwrap()
            .1
    };
    let source = find(
        "776-items.cap",
        clientbound_v776::play_clientbound::MERCHANT_OFFERS,
    );
    let expected = find(
        "775-items.cap",
        clientbound_v775::play_clientbound::MERCHANT_OFFERS,
    );
    assert_eq!(
        translate(
            &hop,
            &mut state,
            Phase::Game,
            clientbound_v776::play_clientbound::MERCHANT_OFFERS,
            &source
        ),
        vec![(
            clientbound_v775::play_clientbound::MERCHANT_OFFERS,
            expected
        )]
    );
}

fn offers(cost: i32, result: i32, entries: &[Vec<u8>]) -> Vec<u8> {
    [
        var(1),
        var(1),
        var(cost),
        var(1),
        var(entries.len().try_into().unwrap()),
        entries.concat(),
        stack_of(result, &[], &[]),
        vec![0, 0],
        [0i32.to_be_bytes(); 5].concat(),
        1f32.to_be_bytes().to_vec(),
        0i32.to_be_bytes().to_vec(),
        var(1),
        var(0),
        vec![0, 0],
    ]
    .concat()
}

#[test]
fn a_26_2_only_entry_of_a_trade_cost_is_removed_and_counted() {
    let hop = hop();
    let mut state = SessionState::new(Settings::default());
    let apple = |protocol| item(protocol, "minecraft:apple");
    let size = |kind| [var(i32::from(kind)), var(16)].concat();
    let offers = |protocol, entries: &[Vec<u8>]| offers(apple(protocol), apple(protocol), entries);
    let content = [
        var(i32::from(newer_id(DataComponentType::SulfurCubeContent))),
        nested_stack_of(apple(776), &[]),
    ]
    .concat();
    let source = offers(
        776,
        &[content, size(newer_id(DataComponentType::MaxStackSize))],
    );
    let expected = offers(775, &[size(older_id(DataComponentType::MaxStackSize))]);
    assert_eq!(
        translate(
            &hop,
            &mut state,
            Phase::Game,
            clientbound_v776::play_clientbound::MERCHANT_OFFERS,
            &source
        ),
        vec![(
            clientbound_v775::play_clientbound::MERCHANT_OFFERS,
            expected
        )]
    );
    assert_eq!(state.counters.degraded, 1);
}

#[test]
fn a_creative_slot_carries_its_stack_up() {
    let hop = hop();
    let mut state = SessionState::new(Settings::default());
    let apple = |protocol| item(protocol, "minecraft:apple");
    let body = |protocol| {
        [
            7i16.to_be_bytes().to_vec(),
            stack_of(apple(protocol), &[], &[]),
        ]
        .concat()
    };
    let mut buf = Vec::new();
    let frame = Frame {
        id: serverbound_v775::play_serverbound::SET_CREATIVE_MODE_SLOT,
        body: &body(775),
    };
    let translated = up(
        &hop,
        &mut state,
        Phase::Game,
        frame,
        &mut Records {
            buf: &mut buf,
            edits: &mut Edits::default(),
        },
    )
    .unwrap();
    assert!(matches!(translated, Translated::Written));
    assert_eq!(
        packets(&buf),
        vec![(
            serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT,
            body(776)
        )]
    );
}

pub fn lengthed(table: &ShapeTable<'_>, body: &[u8]) -> Vec<u8> {
    let (slot, stack) = body.split_at(2);
    let mut out = slot.to_vec();
    match add_lengths(table, stack, &mut out, &mut Budget::default()) {
        Ok(()) => out,
        Err(_) => body.to_vec(),
    }
}

pub fn unlengthed(body: &[u8]) -> Vec<u8> {
    let (slot, stack) = body.split_at(2);
    let mut out = slot.to_vec();
    strip_lengths(&SHAPES_776, stack, &mut out, &mut Budget::default()).unwrap();
    out
}

fn riding_cube(protocol: i32, cube: &str, held: &str) -> Vec<u8> {
    let mut body = NbtCompound::new();
    body.put_string("id", held.to_owned());
    let mut equipment = NbtCompound::new();
    equipment.put_component("body", body);
    let mut passenger = NbtCompound::new();
    passenger.put_string("id", cube.to_owned());
    passenger.put_component("equipment", equipment);
    let mut data = NbtCompound::new();
    data.put(
        "Passengers",
        NbtTag::List(vec![NbtTag::Compound(passenger)]),
    );
    let mut out = var(id(protocol, "minecraft:entity_type", "minecraft:pig"));
    data.encode(&mut out).unwrap();
    out
}

#[test]
fn a_bee_and_entity_data_take_the_same_substitutes_on_the_wire() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let data = |protocol, (cube, held)| {
        (
            DataComponentType::EntityData,
            riding_cube(protocol, cube, held),
        )
    };
    let bees = |protocol, (cube, held)| {
        let occupant = [riding_cube(protocol, cube, held), var(10), var(20)].concat();
        (DataComponentType::Bees, [var(1), occupant].concat())
    };
    let source = ("minecraft:sulfur_cube", "minecraft:cinnabar");
    let target = ("minecraft:slime", "minecraft:granite");
    for (kind, value, component, expected) in [
        (data(776, source), data(775, target)),
        (bees(776, source), bees(775, target)),
    ]
    .map(|(sent, got)| (sent.0, sent.1, got.0, got.1))
    {
        let stack = stack_of(apple(776), &[(newer_id(kind), value)], &[]);
        assert_eq!(
            stack_down(&stack),
            (
                stack_of(apple(775), &[(older_id(component), expected)], &[]),
                0
            ),
            "{component:?}"
        );
    }
}
