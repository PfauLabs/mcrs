use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{FrameTransform, Subjects};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation_core::Schema;

use crate::capture::{records_of, split};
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

fn compound(entries: Vec<(&str, NbtTag)>) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (name, value) in entries {
        compound.put(name, value);
    }
    NbtTag::Compound(compound)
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
    without_nbt_budget(|| NbtTag::decode(&mut rest)).unwrap()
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
    let text = without_nbt_budget(|| NbtTag::decode(&mut &got[..])).unwrap();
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
