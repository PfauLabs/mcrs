use std::collections::BTreeMap;

use crate::driver::down;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};

const LOGIN: u8 = 2;
const PLAY: u8 = 4;
const CLIENTBOUND: u8 = 1;
const HEADER: usize = 18;
const NEW_KEYS: [&str; 3] = [
    "minecraft:sulfur_caves",
    "minecraft:sulfur_cube_hot",
    "minecraft:bounce",
];
const CHANGED_DATA: (&str, &str) = ("minecraft:timeline", "minecraft:day");
const STATIC_TAG_REGISTRIES: [&str; 5] = [
    "minecraft:block",
    "minecraft:item",
    "minecraft:entity_type",
    "minecraft:fluid",
    "minecraft:game_event",
];

pub struct Record {
    pub phase: Phase,
    pub id: i32,
    pub body: Vec<u8>,
}

pub fn split(packet: &[u8]) -> (i32, Vec<u8>) {
    let mut input = packet;
    let id = VarInt::decode(&mut input).unwrap().0;
    (id, input.to_vec())
}

pub fn capture(protocol: i32) -> Vec<Record> {
    records(&format!("{protocol}.cap"))
}

pub fn records(file: &str) -> Vec<Record> {
    let path = format!(
        "{}/tests/fixtures/{file}",
        std::path::Path::new(".").display()
    );
    let data = std::fs::read(path).unwrap();
    let mut rest = data.strip_prefix(b"MCRSCAP\x01").unwrap();
    let mut records = Vec::new();
    while !rest.is_empty() {
        let (header, tail) = rest.split_at_checked(HEADER).unwrap();
        let length =
            usize::try_from(u32::from_be_bytes(header[14..18].try_into().unwrap())).unwrap();
        let (packet, tail) = tail.split_at_checked(length).unwrap();
        rest = tail;
        assert_eq!(header[8], CLIENTBOUND);
        let phase = if header[9] == LOGIN {
            Phase::Login
        } else if header[9] == PLAY {
            Phase::Game
        } else {
            Phase::Configuration
        };
        let (id, body) = split(packet);
        records.push(Record { phase, id, body });
    }
    records
}

fn translated() -> Vec<Record> {
    let schema = |protocol| Schema::of(protocol).unwrap();
    let hop = HopContext::new(schema(776), schema(775)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(776), schema(775)).unwrap();
    let mut records = Vec::new();
    for Record { phase, id, body } in capture(776) {
        let mut buf = Vec::new();
        let frame = Frame { id, body: &body };
        match down(
            &hop,
            &mut state,
            phase,
            frame,
            &mut Records {
                buf: &mut buf,
                edits: &mut Edits::default(),
            },
        )
        .unwrap()
        {
            Translated::Unchanged => records.push(Record { phase, id, body }),
            Translated::Written => {
                let mut rest = buf.as_slice();
                while let Some((length, tail)) = rest.split_first_chunk::<4>() {
                    let (packet, tail) = tail
                        .split_at_checked(usize::try_from(u32::from_be_bytes(*length)).unwrap())
                        .unwrap();
                    rest = tail;
                    let (id, body) = split(packet);
                    records.push(Record { phase, id, body });
                }
            }
        }
    }
    records
}

fn bodies(records: &[Record], id: i32) -> Vec<&[u8]> {
    records
        .iter()
        .filter(|record| record.phase == Phase::Configuration && record.id == id)
        .map(|record| record.body.as_slice())
        .collect()
}

pub fn sorted(tag: NbtTag) -> NbtTag {
    match tag {
        NbtTag::Compound(mut compound) => {
            compound.child_tags = compound
                .child_tags
                .into_iter()
                .map(|(name, child)| (name, sorted(child)))
                .collect();
            compound.child_tags.sort_by(|a, b| a.0.cmp(&b.0));
            NbtTag::Compound(compound)
        }
        NbtTag::List(list) => NbtTag::List(list.into_iter().map(sorted).collect()),
        other => other,
    }
}

type Registries = Vec<(String, BTreeMap<String, NbtTag>)>;

fn registries(records: &[Record]) -> Registries {
    bodies(
        records,
        clientbound_v775::configuration_clientbound::REGISTRY_DATA,
    )
    .into_iter()
    .map(|mut body| {
        let packet = without_nbt_budget(|| ClientboundRegistryData::decode(&mut body)).unwrap();
        let entries = packet
            .entries
            .into_iter()
            .map(|entry| {
                (
                    entry.id.to_string(),
                    sorted(entry.data.unwrap().into_owned()),
                )
            })
            .collect();
        (packet.registry.to_string(), entries)
    })
    .collect()
}

type Tags = BTreeMap<(String, String), Vec<i32>>;

fn tags(records: &[Record]) -> Tags {
    let [mut body] = bodies(
        records,
        clientbound_v775::configuration_clientbound::UPDATE_TAGS,
    )[..] else {
        panic!("one update_tags packet");
    };
    let packet = ClientboundUpdateTags::decode(&mut body).unwrap();
    let mut tags = BTreeMap::new();
    for registry in packet.registries {
        for group in registry.tags {
            let entries = group.entries.iter().map(|entry| entry.0).collect();
            tags.insert(
                (registry.registry.to_string(), group.name.to_string()),
                entries,
            );
        }
    }
    tags
}

#[test]
fn a_26_2_login_and_configuration_translate_to_the_26_1_2_capture() {
    let expected = capture(775);
    let got = translated();

    let login = |records: &[Record]| {
        records
            .iter()
            .find(|record| {
                record.phase == Phase::Login
                    && record.id == clientbound_v775::login_clientbound::LOGIN_FINISHED
            })
            .map(|record| record.body.clone())
    };
    assert_eq!(login(&got), login(&expected));

    let expected_registries = registries(&expected);
    let got_registries = registries(&got);
    let names = |registries: &Registries| -> Vec<String> {
        registries.iter().map(|(name, _)| name.clone()).collect()
    };
    assert_eq!(names(&got_registries), names(&expected_registries));
    for ((registry, got), (_, expected)) in got_registries.iter().zip(&expected_registries) {
        for (key, body) in got {
            if (registry.as_str(), key.as_str()) == CHANGED_DATA {
                continue;
            }
            match expected.get(key) {
                Some(expected) => assert_eq!(body, expected, "{registry} {key}"),
                None => assert!(NEW_KEYS.contains(&key.as_str()), "{registry} {key}"),
            }
        }
        assert!(
            expected.keys().all(|key| got.contains_key(key)),
            "{registry}"
        );
    }

    let got_tags = tags(&got);
    for ((registry, name), entries) in tags(&expected) {
        let translated = got_tags.get(&(registry.clone(), name.clone()));
        assert!(translated.is_some(), "{registry} {name}");
        if STATIC_TAG_REGISTRIES.contains(&registry.as_str()) {
            let mut translated = translated.unwrap().clone();
            let mut entries = entries;
            translated.sort_unstable();
            entries.sort_unstable();
            assert_eq!(translated, entries, "{registry} {name}");
        }
    }
}
