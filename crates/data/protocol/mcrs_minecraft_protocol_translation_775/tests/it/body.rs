use mcrs_minecraft_registry_fixtures::sorted;
use std::borrow::Cow;

use crate::driver::down;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{Decode, Encode, record_packets};
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::parse_tag;

use crate::capture::split;

#[test]
fn a_body_of_a_synchronized_registry_takes_the_26_1_form() {
    let cases = [
        (
            "minecraft:dimension_type",
            r#"{infiniburn: ["minecraft:fire"], height: 384}"#,
            r##"{infiniburn: "#minecraft:infiniburn_overworld", height: 384}"##,
        ),
        (
            "minecraft:dimension_type",
            r#"{infiniburn: "minecraft:fire"}"#,
            r##"{infiniburn: "#minecraft:infiniburn_overworld"}"##,
        ),
        (
            "minecraft:dimension_type",
            r##"{infiniburn: "#minecraft:infiniburn_end"}"##,
            r##"{infiniburn: "#minecraft:infiniburn_end"}"##,
        ),
        (
            "minecraft:test_environment",
            r#"{type: "minecraft:all_of", definitions: [{type: "minecraft:difficulty", difficulty: "hard"}]}"#,
            r#"{type: "minecraft:all_of", definitions: [{type: "minecraft:all_of", definitions: []}]}"#,
        ),
        (
            "minecraft:jukebox_song",
            r#"{sound_event: "minecraft:music_disc.bounce", length_in_seconds: 9.0f}"#,
            r#"{sound_event: {sound_id: "minecraft:music_disc.bounce"}, length_in_seconds: 9.0f}"#,
        ),
        (
            "minecraft:jukebox_song",
            r#"{description: {text: "a", extra: ["minecraft:block.cinnabar.break"]}}"#,
            r#"{description: {text: "a", extra: ["minecraft:block.cinnabar.break"]}}"#,
        ),
        (
            "minecraft:worldgen/biome",
            r#"{music: [{data: {sound: "minecraft:music.overworld.sulfur_caves"}}], sounds: ["minecraft:music_disc.bounce", "minecraft:block.cinnabar.break"]}"#,
            r#"{music: [{data: {sound: "minecraft:music.overworld.dripstone_caves"}}], sounds: [{sound_id: "minecraft:music_disc.bounce"}, {sound_id: "minecraft:block.stone.break"}]}"#,
        ),
        (
            "minecraft:enchantment",
            r#"{predicate: {"minecraft:type_specific/sheep": {sheared: 1b}, "minecraft:type_specific/cube_mob": {size: 2}, "minecraft:entity_tags": ["a"], "minecraft:entity_type": "minecraft:sulfur_cube", "minecraft:vehicle": {"minecraft:flags": {is_on_fire: 1b}}}}"#,
            r#"{predicate: {type: "minecraft:slime", type_specific: {type: "minecraft:slime", size: 2}, vehicle: {flags: {is_on_fire: 1b}}}}"#,
        ),
        (
            "minecraft:enchantment",
            r#"{components: {"minecraft:sulfur_cube_content": {}, "!minecraft:sulfur_cube_content": {}, "minecraft:damage": 1}}"#,
            r#"{components: {"minecraft:damage": 1}}"#,
        ),
    ];
    for (registry, source, expected) in cases {
        assert_eq!(
            sorted(registry_down(registry, source).0),
            sorted(parse_tag(expected).unwrap()),
            "{source}"
        );
    }
}

#[test]
fn each_removed_value_of_a_component_in_a_body_is_counted_and_a_removed_type_is_not() {
    let cases = [
        (
            r#"{components: {"minecraft:sulfur_cube_content": {}, "!minecraft:sulfur_cube_content": {}}}"#,
            "{components: {}}",
            1,
        ),
        (
            r#"{components: {"minecraft:attribute_modifiers": [{type: "minecraft:bounciness", id: "a", amount: 1.0d, operation: "add_value"}, {type: "minecraft:armor", id: "b", amount: 1.0d, operation: "add_value"}, {type: "bounciness", id: "c", amount: 1.0d, operation: "add_value"}]}}"#,
            r#"{components: {"minecraft:attribute_modifiers": [{type: "minecraft:armor", id: "b", amount: 1.0d, operation: "add_value"}]}}"#,
            2,
        ),
        (
            r#"{components: {"minecraft:block_entity_data": {id: "minecraft:potent_sulfur"}, "!minecraft:block_entity_data": {}}}"#,
            r#"{components: {"!minecraft:block_entity_data": {}}}"#,
            1,
        ),
        (
            r#"{components: {"minecraft:bundle_contents": [{id: "minecraft:apple", count: 1, components: {"minecraft:sulfur_cube_content": {id: "minecraft:apple"}, "minecraft:damage": 1}}]}}"#,
            r#"{components: {"minecraft:bundle_contents": [{id: "minecraft:apple", count: 1, components: {"minecraft:damage": 1}}]}}"#,
            1,
        ),
        (
            r#"{predicates: {"minecraft:sulfur_cube_content": {}, "minecraft:damage": {durability: 1}}}"#,
            r#"{predicates: {"minecraft:damage": {durability: 1}}}"#,
            1,
        ),
        (
            r#"{components: {"minecraft:block_entity_data": {id: "minecraft:chest"}}}"#,
            r#"{components: {"minecraft:block_entity_data": {id: "minecraft:chest"}}}"#,
            0,
        ),
    ];
    for (source, expected, dropped) in cases {
        let (got, counted) = registry_down("minecraft:enchantment", source);
        assert_eq!(
            (sorted(got), counted),
            (sorted(parse_tag(expected).unwrap()), dropped),
            "{source}"
        );
    }
}

fn registry_down(registry: &'static str, source: &str) -> (NbtTag, u64) {
    let schema = |protocol| Schema::of(protocol).unwrap();
    let hop = HopContext::new(schema(776), schema(775)).unwrap();
    let mut state = SessionState::new(Settings::default());
    let packet = ClientboundRegistryData {
        registry: ResourceLocation::new_static(registry).unwrap(),
        entries: vec![Entry {
            id: ResourceLocation::new_static("minecraft:entry").unwrap(),
            data: Some(Cow::Owned(parse_tag(source).unwrap())),
        }],
    };
    let mut body = Vec::new();
    packet.encode(&mut body).unwrap();
    let frame = Frame {
        id: clientbound_v776::configuration_clientbound::REGISTRY_DATA,
        body: &body,
    };
    let mut buf = Vec::new();
    let written = down(
        &hop,
        &mut state,
        Phase::Configuration,
        frame,
        &mut Records {
            buf: &mut buf,
            edits: &mut Edits::default(),
        },
    );
    assert_eq!(written.unwrap(), Translated::Written, "{source}");
    let mut records = record_packets(&buf);
    let (id, body) = split(records.next().unwrap().unwrap());
    assert_eq!(records.next(), None, "one record");
    assert_eq!(
        id,
        clientbound_v775::configuration_clientbound::REGISTRY_DATA
    );
    let mut input = body.as_slice();
    let packet = without_nbt_budget(|| ClientboundRegistryData::decode(&mut input)).unwrap();
    let got = packet.entries[0].data.clone().unwrap().into_owned();
    (got, state.counters.degraded)
}
