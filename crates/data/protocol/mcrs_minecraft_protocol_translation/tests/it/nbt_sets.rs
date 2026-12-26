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

fn lock(items: &[&str], attributes: &[&str]) -> NbtTag {
    let modifier = compound(vec![("attribute", strings(attributes))]);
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

fn sent_lock(client: i32, lock: &NbtTag) -> NbtTag {
    let profile = older_profiles()
        .find(|profile| profile.protocol() == client)
        .unwrap();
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
    let mut packet = Vec::new();
    VarInt(play_clientbound::SET_CURSOR_ITEM)
        .encode(&mut packet)
        .unwrap();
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
    let mut rest = split(records_of(&records)[0]).1;
    for _ in 0..5 {
        VarInt::decode(&mut rest).unwrap();
    }
    without_nbt_budget(|| NbtTag::decode(&mut rest)).unwrap()
}

#[test]
fn an_older_client_gets_no_name_that_it_lacks_in_an_nbt_set() {
    let rows: [(i32, &str, &str, &[&str], &[&str]); 4] = [
        (
            777,
            "minecraft:ice_ball",
            "minecraft:snowball",
            &["minecraft:armor"],
            &["minecraft:armor"],
        ),
        (
            776,
            "minecraft:black_cushion",
            "minecraft:black_carpet",
            &["minecraft:armor"],
            &["minecraft:armor"],
        ),
        (
            775,
            "minecraft:sulfur_cube_bucket",
            "minecraft:tadpole_bucket",
            &["minecraft:air_drag_modifier"],
            &[],
        ),
        (
            774,
            "minecraft:golden_dandelion",
            "minecraft:dandelion",
            &["minecraft:armor"],
            &["minecraft:armor"],
        ),
    ];
    for (client, new, substitute, attributes, kept) in rows {
        assert_eq!(
            sent_lock(client, &lock(&[new, "minecraft:stone"], attributes)),
            lock(&[substitute, "minecraft:stone"], kept),
            "client {client}"
        );
    }
}
