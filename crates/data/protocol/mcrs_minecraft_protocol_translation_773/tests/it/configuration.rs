use std::borrow::Cow;

use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundUpdateTags, Entry, RegistryTags, TagGroup,
};
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v773 as clientbound_v773;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774 as clientbound_v774;
use mcrs_minecraft_protocol_translation::Hop;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, Schema, SessionState, Settings, TranslateError,
};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Packets, Session, encoded, split};

const SOURCE_ONLY_REGISTRIES: [&str; 2] =
    ["minecraft:zombie_nautilus_variant", "minecraft:timeline"];
const CAPTURE: &str =
    "crates/data/protocol/mcrs_minecraft_protocol_translation_775/tests/fixtures/775.cap";
const HEADER: usize = 18;
const CONFIGURATION: u8 = 3;
const BIOME: &str = "minecraft:worldgen/biome";
const DIMENSION_TYPE: &str = "minecraft:dimension_type";

fn records_of(buf: &[u8]) -> Packets {
    let mut rest = buf;
    let mut packets = Vec::new();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let (packet, tail) = tail
            .split_at_checked(usize::try_from(u32::from_be_bytes(*length)).unwrap())
            .unwrap();
        rest = tail;
        packets.push(split(packet));
    }
    packets
}

fn newer_configuration() -> Packets {
    let path = format!(
        "{}/{CAPTURE}",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let data = std::fs::read(path).unwrap();
    let mut rest = data.strip_prefix(b"MCRSCAP\x01").unwrap();
    let hop = HopContext::new(Schema::of(775).unwrap(), Schema::of(774).unwrap()).unwrap();
    let mut shared = SessionState::new(
        Settings::default(),
        Schema::of(775).unwrap(),
        Schema::of(774).unwrap(),
    )
    .unwrap();
    let mut states = mcrs_minecraft_protocol_translation::HopStates::default();
    let stage = Hop::V774.route().last().unwrap().down;
    let (mut edits, mut rebuilt) = (Edits::default(), Vec::new());
    let mut packets = Vec::new();
    while let Some((header, tail)) = rest.split_first_chunk::<HEADER>() {
        let length = usize::try_from(u32::from_be_bytes(*header[14..].first_chunk().unwrap()));
        let (packet, tail) = tail.split_at_checked(length.unwrap()).unwrap();
        rest = tail;
        if header[9] != CONFIGURATION {
            continue;
        }
        let (id, body) = split(packet);
        let mut buf = Vec::new();
        let translated = stage(
            &hop,
            &mut shared,
            &mut states,
            Phase::Configuration,
            Frame { id, body: &body },
            Records {
                buf: &mut buf,
                edits: &mut edits,
            },
            &mut rebuilt,
        )
        .unwrap();
        if translated == Translated::Unchanged {
            let plan = hop.plans.down(Phase::Configuration).unwrap();
            packets.push((plan.renumber(id).unwrap(), body));
        } else {
            packets.extend(records_of(&buf));
        }
    }
    packets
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

fn update_tags(body: &[u8]) -> ClientboundUpdateTags<'_> {
    let mut input = body;
    let packet = ClientboundUpdateTags::decode(&mut input).unwrap();
    assert!(input.is_empty());
    packet
}

fn tag<'p>(packet: &'p ClientboundUpdateTags<'_>, registry: &str, name: &str) -> &'p [VarInt] {
    packet
        .registries
        .iter()
        .find(|tags| tags.registry == registry)
        .and_then(|tags| tags.tags.iter().find(|tag| tag.name == name))
        .map_or_else(
            || panic!("no tag {name} of {registry}"),
            |tag| tag.entries.as_slice(),
        )
}

#[test]
fn a_1_21_10_configuration_loses_the_source_only_registries_and_takes_the_held_order() {
    let mut session = Session::new();
    let mut held = Vec::new();
    let mut written = Vec::new();
    for (id, body) in newer_configuration() {
        let got = session.down(Phase::Configuration, id, &body);
        if id == clientbound_v774::configuration_clientbound::REGISTRY_DATA {
            held.push(decoded(&body).registry);
            assert_eq!(got, [], "a registry data packet waits for the tags");
        }
        for (id, body) in got {
            if id == clientbound_v773::configuration_clientbound::REGISTRY_DATA {
                written.push(decoded(&body).registry);
            }
        }
    }
    for name in SOURCE_ONLY_REGISTRIES {
        assert!(held.iter().any(|held| held == name), "{name}");
    }
    held.retain(|name| !SOURCE_ONLY_REGISTRIES.contains(&name.as_str()));
    assert_eq!(written, held);
    assert_eq!(session.counters().dropped, 0);
}

fn registry_data(registry: &'static str, entries: &[(&'static str, &str)]) -> Vec<u8> {
    encoded(&ClientboundRegistryData {
        registry: ResourceLocation::new_static(registry).unwrap(),
        entries: entries
            .iter()
            .map(|(key, snbt)| Entry {
                id: ResourceLocation::new_static(key).unwrap(),
                data: Some(Cow::Owned(parse_tag(snbt).unwrap())),
            })
            .collect(),
    })
}

fn released(session: &mut Session, sent: &[Vec<u8>], last: (i32, Vec<u8>)) -> Packets {
    for body in sent {
        let got = session.down(
            Phase::Configuration,
            clientbound_v774::configuration_clientbound::REGISTRY_DATA,
            body,
        );
        assert_eq!(got, []);
    }
    session.down(Phase::Configuration, last.0, &last.1)
}

fn finish() -> (i32, Vec<u8>) {
    (
        clientbound_v774::configuration_clientbound::FINISH_CONFIGURATION,
        Vec::new(),
    )
}

fn bodies(packets: &Packets, registry: &str) -> Vec<NbtTag> {
    packets
        .iter()
        .filter(|(id, _)| *id == clientbound_v773::configuration_clientbound::REGISTRY_DATA)
        .map(|(_, body)| decoded(body))
        .filter(|packet| packet.registry == registry)
        .flat_map(|packet| packet.entries)
        .map(|(_, data)| sorted(data.unwrap()))
        .collect()
}

#[test]
fn a_dimension_type_takes_the_1_21_10_fields() {
    let cases: [(&str, &'static str, &str, &str, u64); 3] = [
        (
            "the overworld floors its cloud height and prunes an attribute that no field reads",
            "minecraft:overworld",
            r##"{has_fixed_time: 0b, skybox: "overworld", cardinal_light: "default", timelines: "#minecraft:in_overworld", has_skylight: 1b, min_y: -64, attributes: {"minecraft:visual/cloud_height": 192.33f, "minecraft:visual/cloud_color": "#ccffffff"}}"##,
            r#"{has_skylight: 1b, min_y: -64, ultrawarm: 0b, natural: 1b, bed_works: 1b, respawn_anchor_works: 0b, piglin_safe: 0b, has_raids: 1b, effects: "minecraft:overworld", cloud_height: 192}"#,
            1,
        ),
        (
            "the nether takes its fixed time and the values of the vanilla table",
            "minecraft:the_nether",
            r#"{has_fixed_time: 1b, skybox: "none", cardinal_light: "nether", attributes: {"minecraft:gameplay/water_evaporates": 1b, "minecraft:gameplay/piglins_zombify": 0b}}"#,
            r#"{fixed_time: 18000L, ultrawarm: 1b, natural: 0b, bed_works: 0b, respawn_anchor_works: 1b, piglin_safe: 1b, has_raids: 0b, effects: "minecraft:the_nether"}"#,
            0,
        ),
        (
            "a dimension type of a data pack reads its own gameplay attributes",
            "minecraft:entry",
            r#"{has_fixed_time: 1b, skybox: "end", cardinal_light: "default", attributes: {"minecraft:gameplay/respawn_anchor_works": 1b, "minecraft:gameplay/bed_rule": {can_sleep: "never", can_set_spawn: "never", explodes: 1b}, "minecraft:gameplay/can_start_raid": 0b}}"#,
            r#"{fixed_time: 6000L, ultrawarm: 0b, natural: 0b, bed_works: 0b, respawn_anchor_works: 1b, piglin_safe: 0b, has_raids: 0b, effects: "minecraft:the_end"}"#,
            0,
        ),
    ];
    for (name, key, source, expected, pruned) in cases {
        let mut session = Session::new();
        let got = released(
            &mut session,
            &[registry_data(DIMENSION_TYPE, &[(key, source)])],
            finish(),
        );
        assert_eq!(
            got.last().map(|packet| packet.0),
            Some(clientbound_v773::configuration_clientbound::FINISH_CONFIGURATION),
            "{name}"
        );
        assert_eq!(
            bodies(&got, DIMENSION_TYPE),
            [sorted(parse_tag(expected).unwrap())],
            "{name}"
        );
        assert_eq!(session.counters().pruned, pruned, "{name}");
    }
}

const OVERWORLD_TYPE: &str = r##"{skybox: "overworld", attributes: {"minecraft:visual/fog_color": "#c0d8ff", "minecraft:visual/sky_color": 7907327}}"##;
const END_TYPE: &str = r#"{skybox: "end", attributes: {"minecraft:visual/fog_color": 1579032}}"#;

fn biome_update(registry: &'static str, tags: &[(&'static str, &[i32])]) -> Vec<u8> {
    encoded(&ClientboundUpdateTags {
        registries: vec![RegistryTags {
            registry: ResourceLocation::new_static(registry).unwrap(),
            tags: tags
                .iter()
                .map(|(name, entries)| TagGroup {
                    name: ResourceLocation::new_static(name).unwrap(),
                    entries: entries.iter().copied().map(VarInt).collect(),
                })
                .collect(),
        }],
    })
}

#[test]
fn a_biome_takes_its_effects_from_the_attributes() {
    let plains = r##"{temperature: 0.8f, effects: {water_color: "#3f76e4", grass_color: 1}, attributes: {"minecraft:visual/water_fog_color": "#050533", "minecraft:visual/ambient_particles": [{particle: {type: "minecraft:white_ash"}, probability: 0.1f}], "minecraft:audio/ambient_sounds": {loop: "minecraft:ambient.basalt_deltas.loop", mood: {sound: "minecraft:ambient.cave", tick_delay: 6000, block_search_extent: 8, offset: 2.0d}, additions: [{sound: "minecraft:ambient.cave", tick_chance: 0.01d}]}, "minecraft:audio/background_music": {default: {sound: "minecraft:music.game", min_delay: 12000, max_delay: 24000, replace_current_music: 0b}}, "minecraft:visual/sky_light_color": "#ffffff"}}"##;
    let end = r#"{temperature: 0.5f, effects: {water_color: 4159204}, attributes: {"minecraft:audio/music_volume": 0.5f}}"#;
    let mut session = Session::new();
    let got = released(
        &mut session,
        &[
            registry_data(
                BIOME,
                &[("minecraft:plains", plains), ("minecraft:the_end", end)],
            ),
            registry_data(
                DIMENSION_TYPE,
                &[
                    ("minecraft:overworld", OVERWORLD_TYPE),
                    ("minecraft:the_end", END_TYPE),
                ],
            ),
        ],
        (
            clientbound_v774::configuration_clientbound::UPDATE_TAGS,
            biome_update(BIOME, &[("minecraft:is_end", &[1])]),
        ),
    );
    let expected = [
        r#"{temperature: 0.8f, effects: {water_color: 4159204, grass_color: 1, fog_color: 12638463, sky_color: 7907327, water_fog_color: 329011, particle: {options: {type: "minecraft:white_ash"}, probability: 0.1f}, ambient_sound: "minecraft:ambient.basalt_deltas.loop", mood_sound: {sound: "minecraft:ambient.cave", tick_delay: 6000, block_search_extent: 8, offset: 2.0d}, additions_sound: {sound: "minecraft:ambient.cave", tick_chance: 0.01d}, music: [{data: {sound: "minecraft:music.game", min_delay: 12000, max_delay: 24000, replace_current_music: 0b}, weight: 1}], music_volume: 1.0f}}"#,
        r"{temperature: 0.5f, effects: {water_color: 4159204, fog_color: 10526880, sky_color: 0, water_fog_color: 329011, music: [], music_volume: 0.5f}}",
    ];
    assert_eq!(
        bodies(&got, BIOME),
        expected.map(|snbt| sorted(parse_tag(snbt).unwrap()))
    );
    assert_eq!(session.counters().pruned, 1);
}

fn effects_of(biome: &str) -> NbtTag {
    let mut session = Session::new();
    let got = released(
        &mut session,
        &[registry_data(BIOME, &[("minecraft:entry", biome)])],
        finish(),
    );
    let mut bodies = bodies(&got, BIOME);
    let Some(NbtTag::Compound(root)) = bodies.pop() else {
        panic!("no biome body");
    };
    root.get("effects").cloned().unwrap()
}

#[test]
fn tr773_cfg_009_the_climate_folds_and_sanitizes_the_entries() {
    let cases: [(&str, &str, &str, NbtTag); 6] = [
        (
            "ENVA-DEV-003 sanitizes an added music volume to 1",
            r#"{"minecraft:audio/music_volume": {modifier: "add", argument: 0.8f}}"#,
            "music_volume",
            NbtTag::Float(1.0),
        ),
        (
            "ENVA-DEV-003 sanitizes a subtracted music volume to 0",
            r#"{"minecraft:audio/music_volume": {modifier: "subtract", argument: 4.0f}}"#,
            "music_volume",
            NbtTag::Float(0.0),
        ),
        (
            "ENVA-MOD-003 a minimum below the default",
            r#"{"minecraft:audio/music_volume": {modifier: "minimum", argument: -0.0f}}"#,
            "music_volume",
            NbtTag::Float(0.0),
        ),
        (
            "ENVA-TYPE-002 an alpha_blend colour argument of 8 digits",
            r##"{"minecraft:visual/fog_color": {modifier: "alpha_blend", argument: "#ffff0000"}}"##,
            "fog_color",
            NbtTag::Int(0xff_0000),
        ),
        (
            "ENVA-TYPE-002 an alpha_blend colour argument as an Int",
            r#"{"minecraft:visual/fog_color": {modifier: "alpha_blend", argument: -16776961}}"#,
            "fog_color",
            NbtTag::Int(0xff),
        ),
        (
            "ENVA-TYPE-002 an alpha_blend colour argument as a list of 4",
            r#"{"minecraft:visual/fog_color": {modifier: "alpha_blend", argument: [0.0f, 1.0f, 0.0f, 1.0f]}}"#,
            "fog_color",
            NbtTag::Int(0xff00),
        ),
    ];
    for (name, attributes, field, expected) in cases {
        let effects = effects_of(&format!("{{effects: {{}}, attributes: {attributes}}}"));
        let NbtTag::Compound(effects) = effects else {
            panic!("{name}");
        };
        let got = effects.get(field).cloned().unwrap();
        match (&got, &expected) {
            (NbtTag::Float(got), NbtTag::Float(expected)) => {
                assert_eq!(got.to_bits(), expected.to_bits(), "{name}");
            }
            _ => assert_eq!(got, expected, "{name}"),
        }
    }
}

#[test]
fn tr773_cfg_009_an_entry_that_cannot_be_read_closes_the_session() {
    let cases: [(&str, &'static str, &'static str, &str); 10] = [
        (
            "ENVA-MOD-001 a unit argument of blend_to_gray above 1",
            BIOME,
            "minecraft:entry",
            r#"{effects: {}, attributes: {"minecraft:visual/fog_color": {modifier: "blend_to_gray", argument: {brightness: 1.5f, factor: 0.5f}}}}"#,
        ),
        (
            "ENVA-MOD-001 an alpha of a float alpha blend below 0",
            BIOME,
            "minecraft:entry",
            r#"{effects: {}, attributes: {"minecraft:audio/music_volume": {modifier: "alpha_blend", argument: {value: 0.5f, alpha: -0.5f}}}}"#,
        ),
        (
            "ENVA-TYPE-004 an override of the music volume above 1",
            BIOME,
            "minecraft:entry",
            r#"{effects: {}, attributes: {"minecraft:audio/music_volume": {modifier: "override", argument: 1.5f}}}"#,
        ),
        (
            "ENVA-TYPE-004 a value of the water fog end distance below 0",
            BIOME,
            "minecraft:entry",
            r#"{effects: {}, attributes: {"minecraft:visual/water_fog_end_distance": -1.0f}}"#,
        ),
        (
            "ENVA-MOD-001 a boolean modifier on a colour",
            BIOME,
            "minecraft:entry",
            r#"{effects: {}, attributes: {"minecraft:visual/sky_color": {modifier: "and", argument: 1b}}}"#,
        ),
        (
            "ENVA-MAP-001 a modifier name that does not exist",
            BIOME,
            "minecraft:entry",
            r#"{effects: {}, attributes: {"minecraft:audio/music_volume": {modifier: "divide", argument: 2.0f}}}"#,
        ),
        (
            "REG-FLD-254 a default music without a sound",
            BIOME,
            "minecraft:entry",
            r#"{effects: {}, attributes: {"minecraft:audio/background_music": {default: {min_delay: 1, max_delay: 2}}}}"#,
        ),
        (
            "ENVA-TYPE-002 an alpha_blend colour argument of 6 digits",
            BIOME,
            "minecraft:entry",
            r##"{effects: {}, attributes: {"minecraft:visual/sky_color": {modifier: "alpha_blend", argument: "#ff0000"}}}"##,
        ),
        (
            "ENVA-TYPE-002 an RGB value of 8 digits",
            BIOME,
            "minecraft:entry",
            r##"{effects: {}, attributes: {"minecraft:visual/sky_color": "#ffff0000"}}"##,
        ),
        (
            "TR773-CFG-004 a bed rule without can_sleep",
            DIMENSION_TYPE,
            "minecraft:entry",
            r#"{skybox: "overworld", attributes: {"minecraft:gameplay/bed_rule": {can_set_spawn: "never", explodes: 1b}}}"#,
        ),
    ];
    for (name, registry, key, body) in cases {
        let mut session = Session::new();
        let held = session.down(
            Phase::Configuration,
            clientbound_v774::configuration_clientbound::REGISTRY_DATA,
            &registry_data(registry, &[(key, body)]),
        );
        assert_eq!(held, [], "{name}");
        let (id, body) = finish();
        let mut buf = Vec::new();
        let got = session.translate_down(Phase::Configuration, Frame { id, body: &body }, &mut buf);
        assert_eq!(got, Err(TranslateError::Unsupported), "{name}");
    }
}

#[test]
fn an_enchantment_loses_the_parts_of_source_only_types() {
    let source = r#"{description: "a", effects: {"minecraft:post_piercing_attack": [{effect: {type: "minecraft:apply_exhaustion", amount: 1.0f}}], "minecraft:post_attack": [{enchanted: "attacker", affected: "victim", effect: {type: "minecraft:apply_impulse", direction: [0.0d, 1.0d, 0.0d]}}, {enchanted: "attacker", affected: "victim", effect: {type: "minecraft:ignite", duration: 4.0f}}], "minecraft:damage": [{effect: {type: "minecraft:add", value: {type: "minecraft:exponent", base: 2.0f, power: 1.0f}}}]}}"#;
    let expected = r#"{description: "a", effects: {"minecraft:post_attack": [{enchanted: "attacker", affected: "victim", effect: {type: "minecraft:ignite", duration: 4.0f}}], "minecraft:damage": []}}"#;
    let mut session = Session::new();
    let got = released(
        &mut session,
        &[registry_data(
            "minecraft:enchantment",
            &[("minecraft:lunge", source)],
        )],
        finish(),
    );
    assert_eq!(
        bodies(&got, "minecraft:enchantment"),
        [sorted(parse_tag(expected).unwrap())]
    );
    assert_eq!(session.counters().degraded, 3);
}

#[test]
fn the_tags_gain_the_two_biome_tags_in_both_states() {
    let swamp = r#"{effects: {}, attributes: {"minecraft:visual/water_fog_end_distance": 8.0f}}"#;
    let ocean = r#"{effects: {}, attributes: {"minecraft:audio/background_music": {default: {sound: "minecraft:music.game", min_delay: 12000, max_delay: 24000}, underwater: {sound: "minecraft:music.under_water", min_delay: 12000, max_delay: 24000}}}}"#;
    let plains = r"{effects: {}}";
    let mut session = Session::new();
    let got = released(
        &mut session,
        &[registry_data(
            BIOME,
            &[
                ("minecraft:swamp", swamp),
                ("minecraft:plains", plains),
                ("minecraft:ocean", ocean),
            ],
        )],
        (
            clientbound_v774::configuration_clientbound::UPDATE_TAGS,
            biome_update(BIOME, &[("minecraft:is_overworld", &[0, 1, 2])]),
        ),
    );
    let (id, body) = got.last().unwrap();
    assert_eq!(
        *id,
        clientbound_v773::configuration_clientbound::UPDATE_TAGS
    );
    let play = session
        .down(
            Phase::Game,
            clientbound_v774::play_clientbound::UPDATE_TAGS,
            &biome_update(BIOME, &[]),
        )
        .pop()
        .unwrap()
        .1;
    let packets = [update_tags(body), update_tags(&play)];
    for packet in &packets {
        assert_eq!(
            tag(packet, BIOME, "minecraft:has_closer_water_fog"),
            [VarInt(0)]
        );
        assert_eq!(
            tag(packet, BIOME, "minecraft:plays_underwater_music"),
            [VarInt(2)]
        );
    }
    let mut session = Session::new();
    let dropped = session.down(
        Phase::Game,
        clientbound_v774::play_clientbound::UPDATE_TAGS,
        &biome_update(SOURCE_ONLY_REGISTRIES[1], &[("minecraft:a", &[0])]),
    );
    let (_, body) = dropped.last().unwrap();
    assert!(update_tags(body).registries.is_empty());
    assert_eq!(session.counters().pruned, 1);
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
