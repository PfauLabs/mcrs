use crate::unknown_names::compound;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack_wire::{add_lengths, strip_lengths};
use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{FrameTransform, PacketFrame, Subjects, Translated};
use mcrs_minecraft_protocol::nbt::Budget;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, EndpointProfile, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation::{Transform, TranslationBuffers};
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};

use crate::capture::{records_of, split};
use crate::known_names::{client_shapes, cursor_and_creative};
use crate::prepared::older_profiles;
use crate::shared_form::joined;
use crate::wire_names;

fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    let keys = &wire_names::of(Schema::of(protocol).unwrap(), "registries.json")[registry];
    let at = keys.iter().position(|other| other == key).unwrap();
    i32::try_from(at).unwrap()
}

fn strings(values: &[&str]) -> NbtTag {
    NbtTag::List(
        values
            .iter()
            .map(|value| NbtTag::String((*value).to_owned()))
            .collect(),
    )
}

fn lock(items: &[&str], attributes: NbtTag) -> NbtTag {
    let modifier = compound(vec![("attribute", attributes)]);
    let modifiers = compound(vec![("contains", NbtTag::List(vec![modifier]))]);
    let predicate = compound(vec![("modifiers", modifiers)]);
    compound(vec![
        ("items", strings(items)),
        (
            "predicates",
            compound(vec![("minecraft:attribute_modifiers", predicate)]),
        ),
    ])
}

fn with_component(lock: NbtTag, component: Option<(&str, NbtTag)>) -> NbtTag {
    let NbtTag::Compound(mut lock) = lock else {
        panic!("a lock is a compound");
    };
    let mut components = NbtCompound::new();
    if let Some((component, value)) = component {
        components.put(component, value);
    }
    lock.put("components", NbtTag::Compound(components));
    NbtTag::Compound(lock)
}

fn sent(client: i32, id: i32, body: Vec<u8>) -> Vec<u8> {
    let profile = older_profiles()
        .find(|profile| profile.protocol() == client)
        .unwrap();
    let mut packet = Vec::new();
    VarInt(id).encode(&mut packet).unwrap();
    packet.extend(body);

    let mut records = BytesMut::new();
    joined(profile, 0)
        .outbound(
            &packet,
            Subjects::Any,
            &mut records,
            &mut TranslationBuffers::default(),
        )
        .unwrap();
    split(records_of(&records)[0]).1.to_vec()
}

fn sent_lock(client: i32, lock: &NbtTag) -> NbtTag {
    let mut body = Vec::new();
    for value in [
        1,
        id(778, "minecraft:item", "minecraft:stick"),
        1,
        0,
        id(778, "minecraft:data_component_type", "minecraft:lock"),
    ] {
        VarInt(value).encode(&mut body).unwrap();
    }
    lock.encode(&mut body).unwrap();
    let got = sent(client, play_clientbound::SET_CURSOR_ITEM, body);
    let mut rest = &got[..];
    for _ in 0..5 {
        VarInt::decode(&mut rest).unwrap();
    }
    NbtTag::decode(&mut rest).unwrap()
}

fn sent_hover(client: i32, lock: &NbtTag) -> NbtTag {
    let hover = compound(vec![
        ("action", NbtTag::String("show_item".to_owned())),
        ("id", NbtTag::String("minecraft:stick".to_owned())),
        ("count", NbtTag::Int(1)),
        (
            "components",
            compound(vec![("minecraft:lock", lock.clone())]),
        ),
    ]);
    let text = compound(vec![
        ("text", NbtTag::String("x".to_owned())),
        ("hover_event", hover),
    ]);
    let mut body = Vec::new();
    text.encode(&mut body).unwrap();
    false.encode(&mut body).unwrap();
    let got = sent(client, play_clientbound::SYSTEM_CHAT, body);
    let text = NbtTag::decode(&mut &got[..]).unwrap();
    let NbtTag::Compound(text) = text else {
        panic!("the text is not a compound: {text:?}");
    };
    text.get_compound("hover_event")
        .and_then(|hover| hover.get_compound("components"))
        .and_then(|components| components.get("minecraft:lock"))
        .unwrap()
        .clone()
}

#[test]
fn an_older_client_gets_no_name_that_it_lacks_in_an_nbt_set() {
    let armor = || strings(&["minecraft:armor"]);
    let drag = || strings(&["minecraft:air_drag_modifier"]);
    let none = || NbtTag::List(Vec::new());
    let items = |item| [item, "minecraft:stone"];
    let rows = [
        (
            777,
            lock(&items("minecraft:ice_ball"), armor()),
            lock(&items("minecraft:snowball"), armor()),
        ),
        (
            776,
            lock(&items("minecraft:black_cushion"), armor()),
            lock(&items("minecraft:black_carpet"), armor()),
        ),
        (
            775,
            lock(&items("minecraft:sulfur_cube_bucket"), drag()),
            lock(&items("minecraft:tadpole_bucket"), none()),
        ),
        (
            774,
            lock(&items("minecraft:golden_dandelion"), armor()),
            lock(&items("minecraft:dandelion"), armor()),
        ),
        (
            775,
            with_component(
                lock(&items("minecraft:sulfur_cube_bucket"), armor()),
                Some((
                    "minecraft:sulfur_cube_content",
                    compound(vec![("id", NbtTag::String("minecraft:stone".to_owned()))]),
                )),
            ),
            with_component(lock(&items("minecraft:tadpole_bucket"), armor()), None),
        ),
        (
            776,
            with_component(
                lock(&items("minecraft:black_cushion"), armor()),
                Some((
                    "minecraft:brewing_fuel",
                    compound(vec![
                        (
                            "uses",
                            NbtTag::String("minecraft:brewing/uses_default".to_owned()),
                        ),
                        (
                            "speed_multiplier",
                            NbtTag::String("minecraft:brewing/speed_default".to_owned()),
                        ),
                    ]),
                )),
            ),
            with_component(lock(&items("minecraft:black_carpet"), armor()), None),
        ),
    ];
    for (client, native, older) in rows {
        assert_eq!(sent_lock(client, &native), older, "client {client}");
    }
    assert_eq!(
        sent_hover(775, &lock(&["minecraft:stone"], drag())),
        lock(&["minecraft:stone"], none()),
        "hover"
    );
}

const COOLDOWN_GROUPS: [(i32, &str, &str); 9] = [
    (769, "minecraft:blue_egg", "minecraft:egg"),
    (
        770,
        "minecraft:black_harness",
        "minecraft:leather_horse_armor",
    ),
    (
        771,
        "minecraft:music_disc_lava_chicken",
        "minecraft:music_disc_13",
    ),
    (772, "minecraft:acacia_shelf", "minecraft:acacia_planks"),
    (
        773,
        "minecraft:camel_husk_spawn_egg",
        "minecraft:camel_spawn_egg",
    ),
    (774, "minecraft:golden_dandelion", "minecraft:dandelion"),
    (
        775,
        "minecraft:music_disc_bounce",
        "minecraft:music_disc_13",
    ),
    (776, "minecraft:black_cushion", "minecraft:black_carpet"),
    (777, "minecraft:ice_ball", "minecraft:snowball"),
];

fn cooled_stack(protocol: i32, group: &str) -> Vec<u8> {
    let mut stack = Vec::new();
    for value in [
        1,
        id(protocol, "minecraft:item", "minecraft:stick"),
        1,
        0,
        id(
            protocol,
            "minecraft:data_component_type",
            "minecraft:use_cooldown",
        ),
    ] {
        VarInt(value).encode(&mut stack).unwrap();
    }
    1.5f32.encode(&mut stack).unwrap();
    Some(group).encode(&mut stack).unwrap();
    stack
}

fn cooldown(group: &str) -> Vec<u8> {
    let mut body = Vec::new();
    group.encode(&mut body).unwrap();
    VarInt(20).encode(&mut body).unwrap();
    body
}

fn cooled_lock(group: &str) -> NbtTag {
    let cooldown = compound(vec![
        ("seconds", NbtTag::Float(1.5)),
        ("cooldown_group", NbtTag::String(group.to_owned())),
    ]);
    compound(vec![(
        "components",
        compound(vec![("minecraft:use_cooldown", cooldown)]),
    )])
}

#[test]
fn a_cooldown_group_follows_the_substitute_of_its_item_in_every_form() {
    for (client, source, substitute) in COOLDOWN_GROUPS {
        assert_eq!(
            sent(client, play_clientbound::COOLDOWN, cooldown(source)),
            cooldown(substitute),
            "packet, client {client}"
        );
        assert_eq!(
            sent(
                client,
                play_clientbound::SET_CURSOR_ITEM,
                cooled_stack(778, source)
            ),
            cooled_stack(client, substitute),
            "network form, client {client}"
        );
        assert_eq!(
            sent_lock(client, &cooled_lock(source)),
            cooled_lock(substitute),
            "NBT form, client {client}"
        );
    }
}

const DATA_COMPONENTS: [(&str, &str, &str); 3] = [
    (
        "minecraft:entity_data",
        "minecraft:entity_type",
        "minecraft:pig",
    ),
    (
        "minecraft:block_entity_data",
        "minecraft:block_entity_type",
        "minecraft:chest",
    ),
    ("minecraft:bees", "minecraft:entity_type", "minecraft:bee"),
];

struct Skips {
    client: &'static EndpointProfile,
    transform: Transform,
}

impl Skips {
    fn new(client: &'static EndpointProfile) -> Self {
        Self {
            client,
            transform: joined(client, 0),
        }
    }

    fn translated(&mut self, component: usize, data: &NbtTag) -> Option<Vec<u8>> {
        let mut packet = Vec::new();
        for value in [
            play_clientbound::SET_CURSOR_ITEM,
            1,
            id(778, "minecraft:item", "minecraft:stick"),
            1,
            0,
        ] {
            VarInt(value).encode(&mut packet).unwrap();
        }
        packet.extend(component_bytes(778, component, data));

        let mut records = BytesMut::new();
        let translated = self.transform.outbound(
            &packet,
            Subjects::Any,
            &mut records,
            &mut TranslationBuffers::default(),
        );
        self.transform.take_outbound_fact();
        match translated.ok()? {
            Translated::Unchanged => Some(packet),
            Translated::Written => Some(
                record_packets(&records)
                    .flat_map(|record| record.expect("a whole record").to_vec())
                    .collect(),
            ),
        }
    }

    fn returned(&mut self, component: usize, data: &NbtTag) -> Option<Vec<u8>> {
        let protocol = self.client.protocol();
        if protocol == 769 {
            return None;
        }
        let mut stack = Vec::new();
        for value in [1, id(protocol, "minecraft:item", "minecraft:stick"), 1, 0] {
            VarInt(value).encode(&mut stack).unwrap();
        }
        stack.extend(component_bytes(protocol, component, data));
        let mut body = SLOT.to_be_bytes().to_vec();
        add_lengths(
            client_shapes(protocol),
            &stack,
            &mut body,
            &mut Budget::default(),
        )
        .ok()?;

        let frame = PacketFrame {
            id: cursor_and_creative(protocol).1,
            body: Bytes::from(body.clone()),
        };
        let mut out = Vec::new();
        let translated =
            self.transform
                .inbound(&frame, &mut out, &mut TranslationBuffers::default());
        let body = match translated.ok()? {
            Translated::Unchanged => body,
            Translated::Written => out.pop()?.body.to_vec(),
        };
        let mut native = Vec::new();
        strip_lengths(&SHAPES, &body[2..], &mut native, &mut Budget::default()).ok()?;
        Some(native)
    }

    fn matches_the_full_walk(&mut self, component: usize, data: &NbtCompound) {
        let lock = if data.get("lock").is_some() {
            "minecraft:lock"
        } else {
            "lock"
        };
        let mut walked = data.clone();
        walked.put(lock, NbtTag::Compound(NbtCompound::new()));
        let data = NbtTag::Compound(data.clone());
        let walked = NbtTag::Compound(walked);
        for hop in [Direction::Down, Direction::Up] {
            let translate = match hop {
                Direction::Down => Self::translated,
                Direction::Up => Self::returned,
            };
            let skipped = translate(self, component, &data);
            let full = translate(self, component, &walked).map(|sent| {
                if skipped.as_ref() == Some(&sent) {
                    sent
                } else {
                    without_the_empty_lock(lock, &sent)
                }
            });
            assert_eq!(
                skipped,
                full,
                "client {} {hop:?} {} {data:?}",
                self.client.protocol(),
                DATA_COMPONENTS[component].0,
            );
        }
    }
}

fn component_bytes(protocol: i32, component: usize, data: &NbtTag) -> Vec<u8> {
    let (component, registry, entry) = DATA_COMPONENTS[component];
    let bees = component == "minecraft:bees";
    let mut bytes = Vec::new();
    VarInt(id(protocol, "minecraft:data_component_type", component))
        .encode(&mut bytes)
        .unwrap();
    if bees {
        VarInt(1).encode(&mut bytes).unwrap();
    }
    VarInt(id(protocol, registry, entry))
        .encode(&mut bytes)
        .unwrap();
    data.encode(&mut bytes).unwrap();
    if bees {
        bytes.extend([1, 5]);
    }
    bytes
}

const SLOT: i16 = 36;

fn without_the_empty_lock(name: &str, sent: &[u8]) -> Vec<u8> {
    let length = u16::try_from(name.len()).unwrap().to_be_bytes();
    let lock = [&[0x0a], &length[..], name.as_bytes(), &[0]].concat();
    let at = sent
        .windows(lock.len())
        .rposition(|window| window == lock)
        .expect("the walk keeps the empty lock");
    [&sent[..at], &sent[at + lock.len()..]].concat()
}

fn shapes(name: &str) -> Vec<NbtCompound> {
    let string = |value: &str| NbtTag::String(value.to_owned());
    let in_a_stack = |value: NbtTag| {
        let item = compound(vec![
            ("id", string("minecraft:stone")),
            ("count", NbtTag::Int(1)),
            ("components", compound(vec![(name, value)])),
        ]);
        compound(vec![("Items", NbtTag::List(vec![item]))])
    };
    let spawned = compound(vec![("entity", compound(vec![("id", string(name))]))]);
    [
        compound(vec![("id", string(name))]),
        compound(vec![("SpawnData", spawned)]),
        compound(vec![("BlockState", compound(vec![("Name", string(name))]))]),
        compound(vec![("value", string(name))]),
        compound(vec![(name, NbtTag::Byte(1))]),
        compound(vec![("values", strings(&[name]))]),
        compound(vec![(name, strings(&[name]))]),
        compound(vec![(name, compound(vec![("Name", string(name))]))]),
        compound(vec![(name, compound(vec![("id", string(name))]))]),
        compound(vec![(
            name,
            NbtTag::List(vec![compound(vec![("id", string("minecraft:brick"))])]),
        )]),
        compound(vec![("type", string(name))]),
        compound(vec![
            (name, string("minecraft:water")),
            ("state", compound(vec![("source", string("false"))])),
        ]),
        in_a_stack(NbtTag::Byte(1)),
        in_a_stack(NbtTag::Int(3)),
        in_a_stack(NbtTag::Long(3)),
        in_a_stack(NbtTag::Float(1.0)),
        in_a_stack(NbtTag::Double(1.0)),
        in_a_stack(compound(Vec::new())),
    ]
    .into_iter()
    .filter_map(|shape| match shape {
        NbtTag::Compound(shape) => Some(shape),
        _ => None,
    })
    .collect()
}

const EVERY_SHAPE: usize = 18;

const NAME_SHAPES: usize = 13;

fn walks_like_the_skip(client: &'static EndpointProfile, names: &[String], count: usize) {
    let mut skips = Skips::new(client);
    for name in names {
        let bare = name.strip_prefix("minecraft:").unwrap_or(name);
        let colon = format!(":{bare}");
        for name in [name.as_str(), bare, colon.as_str()] {
            for data in shapes(name).into_iter().take(count) {
                for component in 0..DATA_COMPONENTS.len() {
                    skips.matches_the_full_walk(component, &data);
                }
            }
        }
    }
}

#[test]
fn a_skipped_nbt_walk_changes_nothing() {
    let names = [
        "minecraft:damage",
        "minecraft:custom_data",
        "minecraft:stone",
        "minecraft:ice_ball",
        "minecraft:attribute_modifiers",
        "minecraft:poplar_leaves",
        "BlockState",
        "sherds",
        "fluids",
    ];
    let names = names.map(str::to_owned);
    for client in older_profiles() {
        walks_like_the_skip(client, &names, EVERY_SHAPE);
    }
}

mod exhaustive {
    use super::*;

    #[test]
    fn a_skipped_nbt_walk_changes_nothing_for_any_name() {
        const COMPONENT_REGISTRIES: [&str; 3] = [
            "minecraft:data_component_type",
            "minecraft:data_component_predicate_type",
            "minecraft:entity_sub_predicate_type",
        ];
        const KEY_REGISTRIES: [&str; 6] = [
            "minecraft:item",
            "minecraft:block",
            "minecraft:sound_event",
            "minecraft:entity_type",
            "minecraft:block_entity_type",
            "minecraft:environment_attribute",
        ];
        let newest = wire_names::of(Schema::of(778).unwrap(), "registries.json");
        for client in older_profiles() {
            let older = wire_names::of(Schema::of(client.protocol()).unwrap(), "registries.json");
            let components = COMPONENT_REGISTRIES
                .into_iter()
                .flat_map(|registry| newest.get(registry).into_iter().flatten().cloned())
                .collect::<Vec<_>>();
            let source_only = KEY_REGISTRIES.into_iter().flat_map(|registry| {
                let held = older.get(registry);
                newest
                    .get(registry)
                    .into_iter()
                    .flatten()
                    .filter(move |name| held.is_none_or(|held| !held.contains(*name)))
                    .cloned()
            });
            walks_like_the_skip(client, &components, EVERY_SHAPE);
            walks_like_the_skip(client, &source_only.collect::<Vec<_>>(), NAME_SHAPES);
        }
    }
}
