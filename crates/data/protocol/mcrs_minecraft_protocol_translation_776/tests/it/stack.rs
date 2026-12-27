use crate::components::{newer_id, older_id, retired};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DataComponentType, MAP_COLOR_776, SWING_ANIMATION_776,
};
use mcrs_minecraft_protocol::{ConnectionState, PacketSide, record_packets};
use mcrs_minecraft_protocol_layout::layouts;
use std::collections::BTreeMap;

use mcrs_minecraft_item_shape::{SHAPES_776, SHAPES_777};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_field::{EntityDataValue, IdValue};
use mcrs_minecraft_protocol_layout::{FlagWidth, Layout, Walker};
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_translation_776::State;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Frame, HopContext, Phase, Records, Schema, SessionState, Settings, TranslateError,
};

use crate::driver::id;

const MAGIC: &[u8] = b"MCRSCAP\x01";
const HEADER: usize = 18;

fn hop() -> HopContext {
    HopContext::new(Schema::of(777).unwrap(), Schema::of(776).unwrap()).unwrap()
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

fn component(kind: u16) -> Vec<u8> {
    var(i32::from(kind))
}

fn stack_of(item: i32, added: &[(u16, Vec<u8>)], removed: &[u16]) -> Vec<u8> {
    let mut out = [var(1), var(item), var(added.len().try_into().unwrap())].concat();
    out.extend(var(removed.len().try_into().unwrap()));
    for (kind, value) in added {
        out.extend(component(*kind));
        out.extend(value);
    }
    for kind in removed {
        out.extend(component(*kind));
    }
    out
}

type Entry = fn(
    &HopContext,
    &mut SessionState,
    &mut State,
    Phase,
    Frame<'_>,
    Records<'_>,
    &mut Vec<u8>,
) -> Result<Translated, TranslateError>;

struct Carrier<'a> {
    entry: Entry,
    id: i32,
    head: &'a [u8],
    tail: &'a [u8],
    counter: fn(&Counters) -> u64,
}

fn session() -> SessionState {
    SessionState::new(Settings::default())
}

fn walked(
    hop: &HopContext,
    carrier: &Carrier<'_>,
    input: &[u8],
) -> Result<(Vec<u8>, u64), TranslateError> {
    walked_in(&mut session(), hop, carrier, input)
}

fn walked_in(
    session: &mut SessionState,
    hop: &HopContext,
    carrier: &Carrier<'_>,
    input: &[u8],
) -> Result<(Vec<u8>, u64), TranslateError> {
    let creative = carrier.id == serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT;
    let body = [carrier.head, input, carrier.tail].concat();
    let body = if creative {
        crate::driver::lengthed(&SHAPES_776, &body)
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
        session,
        &mut State::default(),
        Phase::Game,
        frame,
        Records {
            buf: &mut buf,
            edits: &mut Edits::default(),
        },
        &mut Vec::new(),
    );
    if translated.is_err() {
        assert!(buf.is_empty());
    }
    let written = match translated? {
        Translated::Written => {
            let mut records = record_packets(&buf);
            let mut packet = records.next().unwrap().unwrap();
            assert_eq!(records.next(), None);
            VarInt::decode(&mut packet).unwrap();
            packet.to_vec()
        }
        Translated::Unchanged => body,
    };
    let written = if creative {
        crate::driver::unlengthed(&written)
    } else {
        written
    };
    let inner = written
        .strip_prefix(carrier.head)
        .and_then(|rest| rest.strip_suffix(carrier.tail))
        .unwrap();
    Ok((inner.to_vec(), (carrier.counter)(&session.counters)))
}

const CURSOR: Carrier<'static> = Carrier {
    entry: crate::driver::hop_down,
    id: clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
    head: &[],
    tail: &[],
    counter: |counters| counters.degraded,
};

const CREATIVE_SLOT: Carrier<'static> = Carrier {
    entry: crate::driver::hop_up,
    id: serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT,
    head: &[0, 0],
    tail: &[],
    counter: |counters| counters.pruned,
};

fn stonecutter_result(protocol: i32) -> (Vec<u8>, Vec<u8>) {
    let display = |name: &str| {
        let display = id(
            protocol,
            "minecraft:slot_display",
            &format!("minecraft:{name}"),
        );
        var(display)
    };
    let stonecutter = id(
        protocol,
        "minecraft:recipe_display",
        "minecraft:stonecutter",
    );
    let head = [
        var(0),
        var(stonecutter),
        display("empty"),
        display("item_stack"),
    ]
    .concat();
    (head, display("empty"))
}

fn edited(hop: &HopContext, input: &[u8]) -> Result<(Vec<u8>, u64), TranslateError> {
    walked(hop, &CURSOR, input)
}

fn counted(input: &[u8]) -> (Vec<u8>, u64) {
    edited(&hop(), input).unwrap()
}

fn down(input: &[u8]) -> Vec<u8> {
    counted(input).0
}

fn up(input: &[u8]) -> Vec<u8> {
    walked(&hop(), &CREATIVE_SLOT, input).unwrap().0
}

fn item(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:item", key)
}

fn description() -> Vec<u8> {
    vec![8, 0, 1, b'x']
}

#[test]
fn an_attack_animation_removal_and_a_swing_animation_removal_swap() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    assert_eq!(
        up(&stack_of(apple(776), &[], &[retired(SWING_ANIMATION_776)])),
        stack_of(
            apple(777),
            &[],
            &[newer_id(DataComponentType::AttackAnimation)]
        )
    );
    assert_eq!(
        down(&stack_of(
            apple(777),
            &[],
            &[newer_id(DataComponentType::AttackAnimation)]
        )),
        stack_of(apple(776), &[], &[retired(SWING_ANIMATION_776)])
    );
}

#[test]
fn a_map_color_is_removed_going_up_and_the_count_follows() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let kept = (older_id(DataComponentType::MaxStackSize), var(16));
    let colour = (retired(MAP_COLOR_776), vec![0, 1, 2, 3]);
    assert_eq!(
        up(&stack_of(apple(776), &[colour, kept.clone()], &[])),
        stack_of(
            apple(777),
            &[(newer_id(DataComponentType::MaxStackSize), var(16))],
            &[]
        )
    );
}

#[test]
fn pot_decorations_change_between_a_list_of_items_and_four_optional_stacks() {
    let sherd = |protocol| item(protocol, "minecraft:angler_pottery_sherd");
    let brick = |protocol| item(protocol, "minecraft:brick");
    let apple = |protocol| item(protocol, "minecraft:apple");
    let side = |item: i32| [vec![1], var(item), var(1), var(0), var(0)].concat();
    let pots_776 = |list: Vec<u8>| (older_id(DataComponentType::PotDecorations), list);
    let pots_777 = |sides: Vec<u8>| (newer_id(DataComponentType::PotDecorations), sides);
    let short_776 = [var(2), var(sherd(776)), var(brick(776))].concat();
    let present_777 = [
        side(sherd(777)),
        side(brick(777)),
        side(brick(777)),
        side(brick(777)),
    ]
    .concat();
    assert_eq!(
        up(&stack_of(apple(776), &[pots_776(short_776)], &[])),
        stack_of(apple(777), &[pots_777(present_777)], &[])
    );
    let absent_777 = [side(sherd(777)), vec![0], vec![0], vec![0]].concat();
    let full_776 = [
        var(4),
        var(sherd(776)),
        var(brick(776)),
        var(brick(776)),
        var(brick(776)),
    ]
    .concat();
    assert_eq!(
        down(&stack_of(apple(777), &[pots_777(absent_777)], &[])),
        stack_of(apple(776), &[pots_776(full_776)], &[])
    );
}

#[test]
fn sherds_of_block_entity_data_go_up_as_four_present_id_only_sides() {
    let sherd = "minecraft:angler_pottery_sherd";
    let side = |id: &str| NbtTag::Compound(nbt_of(vec![("id", string(id))]));
    let brick = || side("minecraft:brick");
    let pot = |protocol| {
        id(
            protocol,
            "minecraft:block_entity_type",
            "minecraft:decorated_pot",
        )
    };
    let value = |protocol, data: NbtCompound| [var(pot(protocol)), nbt_bytes(&data)].concat();
    let apple = |protocol| item(protocol, "minecraft:apple");
    let table = [
        (
            vec![string(sherd), string("minecraft:brick")],
            vec![side(sherd), brick(), brick(), brick()],
        ),
        (vec![], vec![brick(), brick(), brick(), brick()]),
    ];
    for (listed, sides) in table {
        let old = nbt_of(vec![("sherds", NbtTag::List(listed))]);
        let new = nbt_of(vec![(
            "sherds",
            NbtTag::Compound(nbt_of(
                ["back", "left", "right", "front"]
                    .into_iter()
                    .zip(sides)
                    .collect(),
            )),
        )]);
        let of =
            |protocol, kind, data| stack_of(apple(protocol), &[(kind, value(protocol, data))], &[]);
        assert_eq!(
            up(&of(776, older_id(DataComponentType::BlockEntityData), old)),
            of(777, newer_id(DataComponentType::BlockEntityData), new)
        );
    }
}

#[test]
fn a_trim_material_is_named_by_an_asset_in_776_and_by_a_palette_in_777() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let darker = [var(1), text("minecraft:iron"), text("iron_darker")].concat();
    let holders = [
        (
            older_id(DataComponentType::Trim),
            newer_id(DataComponentType::Trim),
            var(1),
        ),
        (
            older_id(DataComponentType::ProvidesTrimMaterial),
            newer_id(DataComponentType::ProvidesTrimMaterial),
            Vec::new(),
        ),
    ];
    for (older_type, newer_type, tail) in holders {
        let material_776 = |asset: &str, map: Vec<u8>| {
            [vec![0], text(asset), map, description(), tail.clone()].concat()
        };
        let material_777 =
            |palette: &str| [vec![0], text(palette), description(), tail.clone()].concat();
        for (asset, map) in [("iron", darker.clone()), ("amethyst", var(0))] {
            let palette = format!("minecraft:trim/{asset}");
            assert_eq!(
                up(&stack_of(
                    apple(776),
                    &[(older_type, material_776(asset, map.clone()))],
                    &[]
                )),
                stack_of(apple(777), &[(newer_type, material_777(&palette))], &[])
            );
            assert_eq!(
                down(&stack_of(
                    apple(777),
                    &[(newer_type, material_777(&palette))],
                    &[]
                )),
                stack_of(apple(776), &[(older_type, material_776(asset, map))], &[])
            );
        }
    }
}

#[test]
fn an_inline_instrument_gains_and_loses_its_durability_damage() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let tail = |duration: f32| {
        [
            duration.to_be_bytes().to_vec(),
            16f32.to_be_bytes().to_vec(),
        ]
        .concat()
    };
    let instrument_776 = [vec![0], var(1), tail(3.0), description()].concat();
    let instrument_777 = [vec![0], var(1), tail(3.0), var(0), description()].concat();
    assert_eq!(
        up(&stack_of(
            apple(776),
            &[(
                older_id(DataComponentType::Instrument),
                instrument_776.clone()
            )],
            &[]
        )),
        stack_of(
            apple(777),
            &[(newer_id(DataComponentType::Instrument), instrument_777)],
            &[]
        )
    );
    let zero = [vec![0], var(1), tail(0.0), var(7), description()].concat();
    let floored = [vec![0], var(1), tail(0.05), description()].concat();
    assert_eq!(
        down(&stack_of(
            apple(777),
            &[(newer_id(DataComponentType::Instrument), zero)],
            &[]
        )),
        stack_of(
            apple(776),
            &[(older_id(DataComponentType::Instrument), floored)],
            &[]
        )
    );
}

#[test]
fn a_teleport_effect_gains_and_loses_its_particle_flag() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let head = [1.6f32.to_be_bytes().to_vec(), var(1), var(1), vec![1]].concat();
    let diameter = 8f32.to_be_bytes().to_vec();
    let consumable_776 = [head.clone(), var(1), var(3), diameter.clone()].concat();
    let consumable_777 = [head, var(1), var(3), diameter, vec![1]].concat();
    assert_eq!(
        up(&stack_of(
            apple(776),
            &[(
                older_id(DataComponentType::Consumable),
                consumable_776.clone()
            )],
            &[]
        )),
        stack_of(
            apple(777),
            &[(
                newer_id(DataComponentType::Consumable),
                consumable_777.clone()
            )],
            &[]
        )
    );
    assert_eq!(
        down(&stack_of(
            apple(777),
            &[(newer_id(DataComponentType::Consumable), consumable_777)],
            &[]
        )),
        stack_of(
            apple(776),
            &[(older_id(DataComponentType::Consumable), consumable_776)],
            &[]
        )
    );
}

fn potion_predicates(entries: &[(i32, Vec<u8>)]) -> Vec<u8> {
    let mut out = [
        var(1),
        vec![0, 0, 0],
        var(0),
        var(entries.len().try_into().unwrap()),
    ]
    .concat();
    for (kind, nbt) in entries {
        out.push(1);
        out.extend(var(*kind));
        out.extend(nbt);
    }
    out
}

#[test]
fn a_potion_predicate_wraps_its_value_going_up_and_unwraps_it_going_down() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let value = [vec![8, 0, 4], b"mild".to_vec()].concat();
    let wrapped = [
        vec![10, 8, 0, 7],
        b"potions".to_vec(),
        vec![0, 4],
        b"mild".to_vec(),
        vec![0],
    ]
    .concat();
    let can_break = older_id(DataComponentType::CanBreak);
    assert_eq!(
        up(&stack_of(
            apple(776),
            &[(can_break, potion_predicates(&[(3, value.clone())]))],
            &[]
        )),
        stack_of(
            apple(777),
            &[(can_break, potion_predicates(&[(3, wrapped.clone())]))],
            &[]
        )
    );
    assert_eq!(
        down(&stack_of(
            apple(777),
            &[(can_break, potion_predicates(&[(3, wrapped)]))],
            &[]
        )),
        stack_of(
            apple(776),
            &[(can_break, potion_predicates(&[(3, value)]))],
            &[]
        )
    );
}

#[test]
fn a_potion_predicate_without_potions_is_cut_going_down() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let other = vec![10, 1, 0, 1, b'a', 1, 0];
    let can_break = older_id(DataComponentType::CanBreak);
    assert_eq!(
        down(&stack_of(
            apple(777),
            &[(can_break, potion_predicates(&[(3, other)]))],
            &[]
        )),
        stack_of(apple(776), &[(can_break, potion_predicates(&[]))], &[])
    );
}

#[test]
fn each_entry_that_the_down_hop_removes_from_a_stack_is_counted() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let waxed = newer_id(DataComponentType::Waxed);
    let compostable = newer_id(DataComponentType::Compostable);
    let can_break = |protocol| match protocol {
        777 => newer_id(DataComponentType::CanBreak),
        _ => older_id(DataComponentType::CanBreak),
    };
    let bundle = |protocol| match protocol {
        777 => newer_id(DataComponentType::BundleContents),
        _ => older_id(DataComponentType::BundleContents),
    };
    let predicate = |protocol, entry: Vec<u8>| {
        let count = var(i32::from(!entry.is_empty()));
        let value = [var(1), vec![0, 0, 0], var(0), count, entry].concat();
        stack_of(apple(protocol), &[(can_break(protocol), value)], &[])
    };
    let presence = [vec![0], component(waxed), vec![10, 0]].concat();
    let potion = [vec![1], var(3), vec![10, 1, 0, 1, b'a', 1, 0]].concat();
    let held = |protocol, added: &[(u16, Vec<u8>)]| {
        let nested = [var(1), nested_stack_of(apple(protocol), added)].concat();
        stack_of(apple(protocol), &[(bundle(protocol), nested)], &[])
    };
    let mild = [vec![8, 0, 4], b"mild".to_vec()].concat();
    let effects = [
        vec![10, 8, 0, 7],
        b"potions".to_vec(),
        vec![0, 4],
        b"mild".to_vec(),
        vec![9, 0, 7],
        b"effects".to_vec(),
        vec![0, 0, 0, 0, 0, 0],
    ]
    .concat();
    let size = |protocol| match protocol {
        777 => (newer_id(DataComponentType::MaxStackSize), var(16)),
        _ => (older_id(DataComponentType::MaxStackSize), var(16)),
    };
    let table = [
        (
            stack_of(apple(777), &[size(777)], &[]),
            stack_of(apple(776), &[size(776)], &[]),
            0,
        ),
        (
            stack_of(apple(777), &[(waxed, vec![])], &[]),
            stack_of(apple(776), &[], &[]),
            1,
        ),
        (
            stack_of(apple(777), &[], &[waxed]),
            stack_of(apple(776), &[], &[]),
            0,
        ),
        (
            stack_of(apple(777), &[], &[compostable]),
            stack_of(apple(776), &[], &[]),
            1,
        ),
        (
            stack_of(item(777, "minecraft:stone"), &[], &[compostable]),
            stack_of(item(776, "minecraft:stone"), &[], &[]),
            0,
        ),
        (held(777, &[(waxed, vec![])]), held(776, &[]), 1),
        (predicate(777, presence), predicate(776, vec![]), 1),
        (predicate(777, potion), predicate(776, vec![]), 1),
        (
            predicate(777, [vec![1], var(3), effects].concat()),
            predicate(776, [vec![1], var(3), mild].concat()),
            1,
        ),
    ];
    for (source, want, cut) in table {
        assert_eq!(counted(&source), (want, cut));
    }
}

#[test]
fn each_value_that_the_down_hop_loses_inside_a_component_is_counted() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let kind = |protocol, newer: u16, older: u16| if protocol == 777 { newer } else { older };
    let instrument = |protocol| {
        kind(
            protocol,
            newer_id(DataComponentType::Instrument),
            older_id(DataComponentType::Instrument),
        )
    };
    let consumable = |protocol| {
        kind(
            protocol,
            newer_id(DataComponentType::Consumable),
            older_id(DataComponentType::Consumable),
        )
    };
    let pots = |protocol| {
        kind(
            protocol,
            newer_id(DataComponentType::PotDecorations),
            older_id(DataComponentType::PotDecorations),
        )
    };
    let single =
        |protocol, kind: u16, value: Vec<u8>| stack_of(apple(protocol), &[(kind, value)], &[]);
    let tail = [3f32.to_be_bytes(), 16f32.to_be_bytes()].concat();
    let teleport = [
        1.6f32.to_be_bytes().to_vec(),
        var(1),
        var(1),
        vec![1],
        var(1),
        var(3),
        8f32.to_be_bytes().to_vec(),
    ]
    .concat();
    let sherd = |protocol| item(protocol, "minecraft:angler_pottery_sherd");
    let brick = item(776, "minecraft:brick");
    let side = |item: i32, count: i32| [vec![1], var(item), var(count), var(0), var(0)].concat();
    let pots_776 = [var(4), var(sherd(776)), var(brick), var(brick), var(brick)].concat();
    let table = [
        (
            single(
                777,
                instrument(777),
                [vec![0], var(1), tail.clone(), var(7), description()].concat(),
            ),
            single(
                776,
                instrument(776),
                [vec![0], var(1), tail.clone(), description()].concat(),
            ),
            1,
        ),
        (
            single(
                777,
                instrument(777),
                [vec![0], var(1), tail.clone(), var(0), description()].concat(),
            ),
            single(
                776,
                instrument(776),
                [vec![0], var(1), tail, description()].concat(),
            ),
            0,
        ),
        (
            single(777, consumable(777), [teleport.clone(), vec![0]].concat()),
            single(776, consumable(776), teleport.clone()),
            1,
        ),
        (
            single(777, consumable(777), [teleport.clone(), vec![1]].concat()),
            single(776, consumable(776), teleport),
            0,
        ),
        (
            single(
                777,
                pots(777),
                [side(sherd(777), 2), vec![0, 0, 0]].concat(),
            ),
            single(776, pots(776), pots_776.clone()),
            1,
        ),
        (
            single(
                777,
                pots(777),
                [side(sherd(777), 1), vec![0, 0, 0]].concat(),
            ),
            single(776, pots(776), pots_776),
            0,
        ),
    ];
    for (source, want, cut) in table {
        assert_eq!(counted(&source), (want, cut));
    }
}

fn nbt_of(fields: Vec<(&str, NbtTag)>) -> NbtCompound {
    NbtCompound {
        child_tags: fields
            .into_iter()
            .map(|(key, tag)| (key.to_owned(), tag))
            .collect(),
    }
}

fn nbt_bytes(compound: &NbtCompound) -> Vec<u8> {
    let mut out = Vec::new();
    compound.encode(&mut out).unwrap();
    out
}

fn string(text: &str) -> NbtTag {
    NbtTag::String(text.to_owned())
}

#[test]
fn a_substituted_cushion_or_straw_bed_gets_the_stack_size_and_cushions_lose_the_equippable() {
    let stack_size = |value| (older_id(DataComponentType::MaxStackSize), var(value));
    let equippable = older_id(DataComponentType::Equippable);
    let kept = (older_id(DataComponentType::RepairCost), var(3));
    let colors = [
        "white",
        "orange",
        "magenta",
        "light_blue",
        "yellow",
        "lime",
        "pink",
        "gray",
        "light_gray",
        "cyan",
        "purple",
        "blue",
        "brown",
        "green",
        "red",
        "black",
    ];
    let mut cases = vec![
        ("straw_bed".to_owned(), "snow".to_owned(), false),
        ("apple".to_owned(), "apple".to_owned(), false),
    ];
    for color in colors {
        cases.push((format!("{color}_cushion"), format!("{color}_carpet"), true));
    }
    for (source, target, loses_equippable) in cases {
        let source = item(777, &format!("minecraft:{source}"));
        let target = item(776, &format!("minecraft:{target}"));
        let removed: &[u16] = if loses_equippable { &[equippable] } else { &[] };
        let added = if source == item(777, "minecraft:apple") {
            vec![]
        } else {
            vec![stack_size(16)]
        };
        assert_eq!(
            down(&stack_of(source, &[], &[])),
            stack_of(target, &added, removed)
        );
    }
    let white = item(777, "minecraft:white_cushion");
    let carpet = item(776, "minecraft:white_carpet");
    assert_eq!(
        down(&stack_of(
            white,
            &[
                (newer_id(DataComponentType::MaxStackSize), var(8)),
                (newer_id(DataComponentType::RepairCost), var(3)),
            ],
            &[newer_id(DataComponentType::Equippable)]
        )),
        stack_of(
            carpet,
            &[
                (older_id(DataComponentType::MaxStackSize), var(8)),
                kept.clone()
            ],
            &[equippable]
        )
    );
    assert_eq!(
        down(&stack_of(white, std::slice::from_ref(&kept), &[])),
        stack_of(carpet, &[stack_size(16), kept], &[equippable])
    );
}

fn nested_stack_of(item: i32, added: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = [
        var(item),
        var(1),
        var(added.len().try_into().unwrap()),
        var(0),
    ]
    .concat();
    for (kind, value) in added {
        out.extend(component(*kind));
        out.extend(value);
    }
    out
}

#[test]
fn a_nested_straw_bed_gets_the_stack_size_of_its_patch_in_each_holder() {
    let bed = item(777, "minecraft:straw_bed");
    let snow = item(776, "minecraft:snow");
    let size = [(older_id(DataComponentType::MaxStackSize), var(16))];
    let list = |stack: Vec<u8>| [var(1), stack].concat();
    let slots = |stack: Vec<u8>| [var(2), vec![0], vec![1], stack].concat();
    let cases: [(u16, u16, fn(Vec<u8>) -> Vec<u8>); 5] = [
        (
            newer_id(DataComponentType::BundleContents),
            older_id(DataComponentType::BundleContents),
            list,
        ),
        (
            newer_id(DataComponentType::ChargedProjectiles),
            older_id(DataComponentType::ChargedProjectiles),
            list,
        ),
        (
            newer_id(DataComponentType::Container),
            older_id(DataComponentType::Container),
            slots,
        ),
        (
            newer_id(DataComponentType::UseRemainder),
            older_id(DataComponentType::UseRemainder),
            |stack| stack,
        ),
        (
            newer_id(DataComponentType::SulfurCubeContent),
            older_id(DataComponentType::SulfurCubeContent),
            |stack| stack,
        ),
    ];
    for (source, target, holder) in cases {
        let outer = |protocol, kind, nested| {
            stack_of(
                item(protocol, "minecraft:bundle"),
                &[(kind, holder(nested))],
                &[],
            )
        };
        assert_eq!(
            down(&outer(777, source, nested_stack_of(bed, &[]))),
            outer(776, target, nested_stack_of(snow, &size)),
            "{target}"
        );
    }
}

#[test]
fn a_map_decoration_of_a_new_structure_becomes_a_red_marker() {
    let decoration = |kind: &str, with_position: bool| {
        let mut fields = vec![("type", string(kind))];
        if with_position {
            fields.extend([
                ("x", NbtTag::Double(1.0)),
                ("z", NbtTag::Double(2.0)),
                ("rotation", NbtTag::Float(0.0)),
            ]);
        }
        NbtTag::Compound(nbt_of(fields))
    };
    let value = |kinds: [(&str, bool); 3]| {
        let fields = kinds
            .into_iter()
            .enumerate()
            .map(|(at, (kind, positioned))| (["a", "b", "c"][at], decoration(kind, positioned)))
            .collect();
        nbt_bytes(&nbt_of(fields))
    };
    let map = item(777, "minecraft:filled_map");
    let map_776 = item(776, "minecraft:filled_map");
    let source = value([
        ("minecraft:mineshaft", true),
        ("minecraft:desert_pyramid", false),
        ("minecraft:player", true),
    ]);
    let expected = value([
        ("minecraft:red_marker", true),
        ("minecraft:desert_pyramid", false),
        ("minecraft:player", true),
    ]);
    assert_eq!(
        down(&stack_of(
            map,
            &[(newer_id(DataComponentType::MapDecorations), source)],
            &[]
        )),
        stack_of(
            map_776,
            &[(older_id(DataComponentType::MapDecorations), expected)],
            &[]
        )
    );
}

#[test]
fn a_decorated_pot_stack_gets_the_sherd_list_and_the_block_state_form() {
    let sherd = NbtTag::Compound(nbt_of(vec![(
        "id",
        string("minecraft:angler_pottery_sherd"),
    )]));
    let state = NbtTag::Compound(nbt_of(vec![
        ("id", string("minecraft:oak_stairs")),
        (
            "properties",
            NbtTag::Compound(nbt_of(vec![("facing", string("east"))])),
        ),
    ]));
    let data = nbt_of(vec![
        (
            "sherds",
            NbtTag::Compound(nbt_of(vec![("back", sherd.clone())])),
        ),
        ("block_state", state),
    ]);
    let pot = |protocol| {
        id(
            protocol,
            "minecraft:block_entity_type",
            "minecraft:decorated_pot",
        )
    };
    let value = |protocol, data: &NbtCompound| [var(pot(protocol)), nbt_bytes(data)].concat();
    let brick = || string("minecraft:brick");
    let expected = nbt_of(vec![
        (
            "sherds",
            NbtTag::List(vec![
                string("minecraft:angler_pottery_sherd"),
                brick(),
                brick(),
                brick(),
            ]),
        ),
        (
            "block_state",
            NbtTag::Compound(nbt_of(vec![
                ("Name", string("minecraft:oak_stairs")),
                (
                    "Properties",
                    NbtTag::Compound(nbt_of(vec![("facing", string("east"))])),
                ),
            ])),
        ),
    ]);
    let apple = |protocol| item(protocol, "minecraft:apple");
    assert_eq!(
        down(&stack_of(
            apple(777),
            &[(
                newer_id(DataComponentType::BlockEntityData),
                value(777, &data)
            )],
            &[]
        )),
        stack_of(
            apple(776),
            &[(
                older_id(DataComponentType::BlockEntityData),
                value(776, &expected)
            )],
            &[]
        )
    );
}

fn typed(protocol: i32, entity: &str, fields: Vec<(&str, NbtTag)>) -> Vec<u8> {
    [
        var(id(protocol, "minecraft:entity_type", entity)),
        nbt_bytes(&nbt_of(fields)),
    ]
    .concat()
}

fn block_state(id: &str, facing: &str) -> NbtTag {
    NbtTag::Compound(nbt_of(vec![
        ("id", string(id)),
        (
            "properties",
            NbtTag::Compound(nbt_of(vec![("facing", string(facing))])),
        ),
    ]))
}

fn old_block_state(name: &str, facing: &str) -> NbtTag {
    NbtTag::Compound(nbt_of(vec![
        ("Name", string(name)),
        (
            "Properties",
            NbtTag::Compound(nbt_of(vec![("facing", string(facing))])),
        ),
    ]))
}

#[test]
fn the_entity_data_of_a_stack_gets_the_block_state_form_and_the_substitute_entity_type() {
    let snow = NbtTag::Compound(nbt_of(vec![
        ("Name", string("minecraft:snow")),
        (
            "Properties",
            NbtTag::Compound(nbt_of(vec![("layers", string("3"))])),
        ),
    ]));
    let cases = [
        (
            typed(
                777,
                "minecraft:falling_block",
                vec![("BlockState", string("minecraft:straw_bed"))],
            ),
            typed(776, "minecraft:falling_block", vec![("BlockState", snow)]),
        ),
        (
            typed(
                777,
                "minecraft:enderman",
                vec![(
                    "carriedBlockState",
                    block_state("minecraft:oak_stairs", "east"),
                )],
            ),
            typed(
                776,
                "minecraft:enderman",
                vec![(
                    "carriedBlockState",
                    old_block_state("minecraft:oak_stairs", "east"),
                )],
            ),
        ),
        (
            typed(
                777,
                "minecraft:cushion",
                vec![("CustomName", string("minecraft:oak_stairs"))],
            ),
            typed(
                776,
                "minecraft:interaction",
                vec![("CustomName", string("minecraft:oak_stairs"))],
            ),
        ),
    ];
    let apple = |protocol| item(protocol, "minecraft:apple");
    for (source, expected) in cases {
        assert_eq!(
            down(&stack_of(
                apple(777),
                &[(newer_id(DataComponentType::EntityData), source)],
                &[]
            )),
            stack_of(
                apple(776),
                &[(older_id(DataComponentType::EntityData), expected)],
                &[]
            )
        );
    }
}

#[test]
fn a_bucket_entity_stays_going_down_and_gets_the_block_state_form_going_up() {
    let bucket = |fields| nbt_bytes(&nbt_of(fields));
    let age = || ("Age", NbtTag::Int(5));
    let apple = |protocol| item(protocol, "minecraft:apple");
    let new_form = bucket(vec![
        age(),
        ("BlockState", block_state("minecraft:oak_stairs", "east")),
    ]);
    let old_form = bucket(vec![
        age(),
        (
            "BlockState",
            old_block_state("minecraft:oak_stairs", "east"),
        ),
    ]);
    let of = |protocol, value: &Vec<u8>| {
        let kind = if protocol == 776 {
            older_id(DataComponentType::BucketEntityData)
        } else {
            newer_id(DataComponentType::BucketEntityData)
        };
        stack_of(apple(protocol), &[(kind, value.clone())], &[])
    };
    assert_eq!(down(&of(777, &new_form)), of(776, &new_form));
    assert_eq!(up(&of(776, &old_form)), of(777, &new_form));
    let plain = bucket(vec![age(), ("Health", NbtTag::Float(3.0))]);
    assert_eq!(down(&of(777, &plain)), of(776, &plain));
}

#[derive(Default)]
struct Found {
    stacks: Vec<Vec<u8>>,
    templates: Vec<Vec<u8>>,
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> &'a [u8] {
    let (head, rest) = input.split_at(count);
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
        Layout::Stack | Layout::Template => {
            let start = *input;
            walker.walk(layout, input).unwrap();
            let span = start[..start.len() - input.len()].to_vec();
            match layout {
                Layout::Stack => found.stacks.push(span),
                _ => found.templates.push(span),
            }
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
        Layout::Switch(cases) => {
            let case = &cases[length(input)];
            locate(walker, case, input, found);
        }
        Layout::EntityData(table) => {
            let mut ahead = *input;
            let serializer = var_int(&mut ahead);
            if table.value(serializer) == Some(EntityDataValue::Id(IdValue::Stack)) {
                *input = ahead;
                locate(walker, &Layout::Stack, input, found);
            } else {
                walker.walk(layout, input).unwrap();
            }
        }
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
            let packed = var_int(input);
            let count = u32::from_ne_bytes(packed.to_ne_bytes()) >> shift;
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

fn be(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0, |value, byte| value << 8 | usize::from(*byte))
}

fn collect(protocol: i32) -> Found {
    let root = std::fs::canonicalize("../../../..")
        .unwrap()
        .display()
        .to_string();
    let names: BTreeMap<String, Vec<String>> = serde_json::from_slice(
        &std::fs::read(format!(
            "{root}/assets/mcrs/protocol_translation/{protocol}/packets.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let bytes = std::fs::read(format!(
        "{root}/crates/data/protocol/mcrs_minecraft_protocol_layout/tests/fixtures/{protocol}-items.cap"
    ))
    .unwrap();
    let layouts = layouts(protocol).unwrap();
    let mut walker = Walker::new(layouts.stacks, |_| {});
    let mut found = Found::default();
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    while !rest.is_empty() {
        let (head, tail) = rest.split_at(HEADER);
        let (mut packet, tail) = tail.split_at(be(&head[14..18]));
        rest = tail;
        let (side, side_kind) = if head[8] == 0 {
            ("serverbound", PacketSide::Serverbound)
        } else {
            ("clientbound", PacketSide::Clientbound)
        };
        let (state, state_kind) = [
            ("handshake", ConnectionState::Handshaking),
            ("status", ConnectionState::Status),
            ("login", ConnectionState::Login),
            ("configuration", ConnectionState::Configuration),
            ("play", ConnectionState::Game),
        ][usize::from(head[9])];
        let table = format!("{state}/{side}");
        let id = length(&mut packet);
        let name = names[&table][id].trim_start_matches("minecraft:");
        let described = layouts.packet(state_kind, side_kind, i32::try_from(id).unwrap());
        if let Some(described) = described {
            locate(&mut walker, &described.layout, &mut packet, &mut found);
            assert!(packet.is_empty(), "{table} {name}");
        }
    }
    found
}

fn check(stacks: &[Vec<u8>], shapes: mcrs_minecraft_item_shape::ShapeTable<'_>, layout: &Layout) {
    let mut walker = Walker::new(shapes, |_| {});
    for rewritten in stacks {
        walker.body(layout, rewritten).unwrap();
    }
}

#[test]
fn every_stack_of_a_26_2_session_rewrites_up_and_every_stack_of_a_26_3_session_rewrites_down() {
    let hop = hop();
    let older_session = collect(776);
    let newer_session = collect(777);
    assert!(older_session.stacks.len() > 500);
    assert!(newer_session.stacks.len() > 500);

    let mut session = session();
    let mut rewritten = Vec::new();
    for source in &older_session.stacks {
        let walked = walked_in(&mut session, &hop, &CREATIVE_SLOT, source);
        rewritten.push(walked.unwrap().0);
    }
    check(&rewritten, SHAPES_777, &Layout::Stack);

    let mut rewritten = Vec::new();
    let mut unmapped = 0;
    for source in &newer_session.stacks {
        match walked_in(&mut session, &hop, &CURSOR, source) {
            Ok((out, _)) => rewritten.push(out),
            Err(TranslateError::MissingMapping { domain, .. }) => {
                assert_eq!(domain, hop.down.item.domain());
                unmapped += 1;
            }
            Err(error) => panic!("{error:?}"),
        }
    }
    check(&rewritten, SHAPES_776, &Layout::Stack);

    let (head, tail) = stonecutter_result(777);
    assert_eq!(stonecutter_result(776), (head.clone(), tail.clone()));
    let template = Carrier {
        entry: crate::driver::hop_down,
        id: clientbound_v777::play_clientbound::PLACE_GHOST_RECIPE,
        head: &head,
        tail: &tail,
        counter: |counters| counters.degraded,
    };
    let mut rewritten = Vec::new();
    for source in &newer_session.templates {
        match walked_in(&mut session, &hop, &template, source) {
            Ok((out, _)) => rewritten.push(out),
            Err(TranslateError::MissingMapping { domain, .. }) => {
                assert_eq!(domain, hop.down.item.domain());
                unmapped += 1;
            }
            Err(error) => panic!("{error:?}"),
        }
    }
    check(&rewritten, SHAPES_776, &Layout::Template);
    assert_eq!(
        unmapped, 0,
        "every stack and template of a 26.3 session has a 26.2 form"
    );
    println!(
        "up {} stacks, down {} stacks ({unmapped} unmapped) and {} templates",
        older_session.stacks.len(),
        newer_session.stacks.len(),
        newer_session.templates.len()
    );
}

#[test]
fn a_map_color_in_nbt_is_removed_going_up_and_each_one_is_counted() {
    let compound = |fields: Vec<(&str, NbtTag)>| NbtTag::Compound(nbt_of(fields));
    let components = |colored: bool, removed: bool| {
        let mut fields = vec![("minecraft:max_stack_size", NbtTag::Int(16))];
        if colored {
            fields.push(("minecraft:map_color", NbtTag::Int(1)));
        }
        if removed {
            fields.push(("!minecraft:map_color", compound(vec![])));
        }
        compound(fields)
    };
    let contains = |colored| {
        compound(vec![(
            "items",
            compound(vec![(
                "contains",
                NbtTag::List(vec![compound(vec![(
                    "components",
                    components(colored, false),
                )])]),
            )]),
        )])
    };
    let exact = |colored| compound(vec![("components", components(colored, colored))]);
    let partial = |colored| {
        compound(vec![(
            "predicates",
            compound(vec![("minecraft:container", contains(colored))]),
        )])
    };
    let hover = |colored| {
        compound(vec![
            ("text", string("x")),
            (
                "hover_event",
                compound(vec![
                    ("action", string("show_item")),
                    ("id", string("minecraft:apple")),
                    ("components", components(colored, colored)),
                ]),
            ),
        ])
    };
    let apple = |protocol| item(protocol, "minecraft:apple");
    let table = [
        (DataComponentType::Lock, exact(true), exact(false), 2),
        (DataComponentType::Lock, partial(true), partial(false), 1),
        (DataComponentType::CustomName, hover(true), hover(false), 2),
    ];
    for (kind, source, target, counted) in table {
        let of = |protocol, kind, value: NbtTag| {
            let NbtTag::Compound(value) = value else {
                panic!("a compound");
            };
            stack_of(apple(protocol), &[(kind, nbt_bytes(&value))], &[])
        };
        assert_eq!(
            walked(&hop(), &CREATIVE_SLOT, &of(776, older_id(kind), source)),
            Ok((of(777, newer_id(kind), target), counted)),
            "{kind:?}"
        );
    }
}
