use std::borrow::Cow;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774 as clientbound_v774;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, encoded, split};

const SOURCE_ONLY_REGISTRIES: [&str; 5] = [
    "minecraft:pig_sound_variant",
    "minecraft:cat_sound_variant",
    "minecraft:cow_sound_variant",
    "minecraft:chicken_sound_variant",
    "minecraft:world_clock",
];
const CAPTURE: &str =
    "crates/data/protocol/mcrs_minecraft_protocol_translation_775/tests/fixtures/775.cap";
const HEADER: usize = 18;
const CONFIGURATION: u8 = 3;

fn configuration_records() -> Vec<(i32, Vec<u8>)> {
    let path = format!(
        "{}/{CAPTURE}",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let data = std::fs::read(path).unwrap();
    let mut rest = data.strip_prefix(b"MCRSCAP\x01").unwrap();
    let mut records = Vec::new();
    while let Some((header, tail)) = rest.split_first_chunk::<HEADER>() {
        let length = usize::try_from(u32::from_be_bytes(*header[14..].first_chunk().unwrap()));
        let (packet, tail) = tail.split_at_checked(length.unwrap()).unwrap();
        rest = tail;
        if header[9] == CONFIGURATION {
            records.push(split(packet));
        }
    }
    records
}

struct Decoded {
    registry: String,
    entries: Vec<(String, Option<NbtTag>)>,
}

fn decoded(body: &[u8]) -> Decoded {
    let mut input = body;
    let packet = without_nbt_budget(|| ClientboundRegistryData::decode(&mut input)).unwrap();
    assert!(input.is_empty());
    Decoded {
        registry: packet.registry.to_string(),
        entries: packet
            .entries
            .into_iter()
            .map(|entry| (entry.id.to_string(), entry.data.map(Cow::into_owned)))
            .collect(),
    }
}

#[test]
fn a_26_1_configuration_loses_only_the_source_only_registries() {
    let mut session = Session::new();
    let mut sent = Vec::new();
    let mut clock = None;
    for (id, body) in configuration_records() {
        if id == clientbound_v775::configuration_clientbound::REGISTRY_DATA {
            let packet = decoded(&body);
            if packet.registry == "minecraft:world_clock" {
                clock = packet
                    .entries
                    .iter()
                    .position(|(key, _)| key == "minecraft:overworld");
            }
            sent.push(packet.registry);
        }
        for (id, body) in session.down(Phase::Configuration, id, &body) {
            if id == clientbound_v774::configuration_clientbound::REGISTRY_DATA {
                let name = decoded(&body).registry;
                assert!(!SOURCE_ONLY_REGISTRIES.contains(&name.as_str()), "{name}");
                sent.retain(|other| *other != name);
            }
        }
    }
    sent.sort();
    let mut expected = SOURCE_ONLY_REGISTRIES.map(str::to_owned).to_vec();
    expected.sort();
    assert_eq!(sent, expected);
    let clock = i32::try_from(clock.unwrap()).unwrap();
    assert_eq!(session.state.registries.writer.get().clock, clock);
    assert_eq!(session.counters().dropped, 0);
}

fn body_down(registry: &'static str, source: &str) -> NbtTag {
    let mut session = Session::new();
    let packet = ClientboundRegistryData {
        registry: ResourceLocation::new_static(registry).unwrap(),
        entries: vec![Entry {
            id: ResourceLocation::new_static("minecraft:entry").unwrap(),
            data: Some(Cow::Owned(parse_tag(source).unwrap())),
        }],
    };
    let got = session.down(
        Phase::Configuration,
        clientbound_v775::configuration_clientbound::REGISTRY_DATA,
        &encoded(&packet),
    );
    let [(id, body)] = got.as_slice() else {
        panic!("{source}: {got:?}");
    };
    assert_eq!(
        *id,
        clientbound_v774::configuration_clientbound::REGISTRY_DATA
    );
    decoded(body).entries.pop().unwrap().1.unwrap()
}

#[test]
fn a_body_takes_the_1_21_11_form() {
    let cases = [
        (
            "minecraft:wolf_sound_variant",
            r#"{adult_sounds: {ambient_sound: "a", death_sound: "b", growl_sound: "c", hurt_sound: "d", pant_sound: "e", whine_sound: "f", step_sound: "g"}, baby_sounds: {ambient_sound: "h"}}"#,
            r#"{ambient_sound: "a", death_sound: "b", growl_sound: "c", hurt_sound: "d", pant_sound: "e", whine_sound: "f"}"#,
        ),
        (
            "minecraft:cat_variant",
            r#"{asset_id: "minecraft:entity/cat/cat_calico", baby_asset_id: "minecraft:entity/cat/cat_calico_baby"}"#,
            r#"{asset_id: "minecraft:entity/cat/calico", baby_asset_id: "minecraft:entity/cat/cat_calico_baby"}"#,
        ),
        (
            "minecraft:pig_variant",
            r#"{asset_id: "minecraft:entity/pig/pig_cold"}"#,
            r#"{asset_id: "minecraft:entity/pig/cold_pig"}"#,
        ),
        (
            "minecraft:frog_variant",
            r#"{asset_id: "minecraft:entity/frog/frog_warm"}"#,
            r#"{asset_id: "minecraft:entity/frog/warm_frog"}"#,
        ),
        (
            "minecraft:cow_variant",
            r#"{asset_id: "minecraft:entity/pig/pig_cold"}"#,
            r#"{asset_id: "minecraft:entity/pig/pig_cold"}"#,
        ),
        (
            "minecraft:dimension_type",
            r#"{attributes: {"minecraft:visual/block_light_tint": "a", "minecraft:visual/sky_color": 1, "minecraft:visual/ambient_light_color": 2}}"#,
            r#"{attributes: {"minecraft:visual/sky_color": 1}}"#,
        ),
        (
            "minecraft:test_environment",
            r#"{type: "minecraft:all_of", definitions: [{type: "minecraft:clock_time", time: 1}, {type: "minecraft:weather", weather: "clear"}]}"#,
            r#"{type: "minecraft:all_of", definitions: [{type: "minecraft:all_of", definitions: []}, {type: "minecraft:weather", weather: "clear"}]}"#,
        ),
    ];
    for (registry, source, expected) in cases {
        assert_eq!(
            sorted(body_down(registry, source)),
            sorted(parse_tag(expected).unwrap()),
            "{registry}: {source}"
        );
    }
}

fn sorted(tag: NbtTag) -> NbtTag {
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
