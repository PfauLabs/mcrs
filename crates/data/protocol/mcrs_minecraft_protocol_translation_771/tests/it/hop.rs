use std::borrow::Cow;
use std::collections::BTreeMap;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundUpdateTags, Entry, RegistryTags, TagGroup,
};
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::configuration_clientbound as target_configuration;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::configuration_clientbound as configuration;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as source;
use mcrs_minecraft_protocol_field::{ENTITY_DATA_772, EntityDataValue, IdValue};
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::configuration_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v772::configuration_serverbound as newer;
use mcrs_minecraft_protocol_translation_771::HOP;
use mcrs_minecraft_protocol_translation_core::EXPLOSION_CENTER_BYTES;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx};
use mcrs_minecraft_resource::ResourceLocation;

const MUSIC_DISC: &[u8] = b"minecraft:music_disc.lava_chicken";

fn schema(protocol: i32) -> Schema {
    Schema::of(protocol).unwrap()
}

fn var_int(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

fn string(text: &str) -> Vec<u8> {
    [
        var_int(i32::try_from(text.len()).unwrap()),
        text.as_bytes().to_vec(),
    ]
    .concat()
}

struct Run {
    hop: HopContext,
    session: SessionState,
    edits: Edits,
    rebuilt: Vec<u8>,
}

impl Run {
    fn new() -> Self {
        Self {
            hop: HopContext::new(schema(772), schema(771)).unwrap(),
            session: SessionState::new(Settings::default(), schema(772), schema(771)).unwrap(),
            edits: Edits::default(),
            rebuilt: Vec::new(),
        }
    }

    fn down(&mut self, phase: Phase, id: i32, body: &[u8]) -> Vec<(i32, Vec<u8>)> {
        let mut buf = Vec::new();
        let translated = rules::down(
            &HOP,
            &mut Ctx::new(
                &self.hop,
                &mut self.session,
                &mut (),
                Records {
                    buf: &mut buf,
                    edits: &mut self.edits,
                },
                &mut self.rebuilt,
            ),
            phase,
            Frame { id, body },
        )
        .unwrap();
        assert_eq!(translated, Translated::Written);
        records(&buf)
    }

    fn up(&mut self, phase: Phase, id: i32, body: &[u8]) -> Vec<(i32, Vec<u8>)> {
        let mut buf = Vec::new();
        rules::up(
            &HOP,
            &mut Ctx::new(
                &self.hop,
                &mut self.session,
                &mut (),
                Records {
                    buf: &mut buf,
                    edits: &mut self.edits,
                },
                &mut self.rebuilt,
            ),
            phase,
            Frame { id, body },
        )
        .unwrap();
        records(&buf)
    }
}

fn records(mut rest: &[u8]) -> Vec<(i32, Vec<u8>)> {
    let mut packets = Vec::new();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let (mut packet, tail) = tail
            .split_at_checked(usize::try_from(u32::from_be_bytes(*length)).unwrap())
            .unwrap();
        rest = tail;
        let id = VarInt::decode(&mut packet).unwrap().0;
        packets.push((id, packet.to_vec()));
    }
    packets
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn a_sound_with_the_new_disc_takes_the_direct_form() {
    let mut run = Run::new();
    let id = (0..4096)
        .find(|id| run.hop.down.sound_event.get(*id).is_none())
        .unwrap();
    let body = [var_int(i32::try_from(id).unwrap() + 1), vec![0; 16]].concat();
    let sent = run.down(Phase::Game, source::SOUND, &body);
    let [(_, body)] = sent.as_slice() else {
        panic!("one packet")
    };
    assert!(body.starts_with(&[var_int(0), string("minecraft:music_disc.lava_chicken")].concat()));
    assert!(contains(body, MUSIC_DISC));
}

fn new_disc(run: &Run) -> (i32, i32) {
    let mut twins = BTreeMap::new();
    let mut disc = None;
    for id in 0..4096 {
        if let Some(target) = run.hop.down.item.get(id)
            && twins.insert(target, id).is_some()
        {
            disc = Some((id, target));
        }
    }
    let (id, target) = disc.unwrap();
    (i32::try_from(id).unwrap(), i32::try_from(target).unwrap())
}

#[test]
fn a_stack_of_the_new_disc_takes_the_disc_13_and_the_rare_rarity() {
    let mut run = Run::new();
    let (id, target) = new_disc(&run);
    let body = [var_int(1), var_int(id), var_int(0), var_int(0)].concat();
    let sent = run.down(Phase::Game, source::SET_CURSOR_ITEM, &body);
    let [(_, body)] = sent.as_slice() else {
        panic!("one packet")
    };
    let head = [var_int(1), var_int(target), var_int(1), var_int(0)].concat();
    assert!(body.starts_with(&head), "{body:?} {head:?}");
    assert_eq!(body.last(), Some(&2));
}

#[test]
fn the_new_disc_in_a_component_takes_the_disc_13_and_the_rare_rarity() {
    let mut run = Run::new();
    let (id, _) = new_disc(&run);
    let plain = [var_int(1), var_int(id), var_int(0), var_int(0)].concat();
    let disc = run.down(Phase::Game, source::SET_CURSOR_ITEM, &plain)[0]
        .1
        .clone();
    let other = run.hop.down.item.get(1).unwrap();
    let holder = |item: i32, components: &[(DataComponentType, Vec<u8>)]| {
        let mut body = [
            var_int(1),
            var_int(item),
            var_int(i32::try_from(components.len()).unwrap()),
            var_int(0),
        ]
        .concat();
        for (key, value) in components {
            let id = run.hop.down.from.component_id(*key).unwrap();
            body.extend([var_int(i32::from(id)), value.clone()].concat());
        }
        body
    };
    let holders = |stack: &[u8]| {
        [
            (DataComponentType::UseRemainder, stack.to_vec()),
            (
                DataComponentType::BundleContents,
                [&[2], stack, stack].concat(),
            ),
            (
                DataComponentType::ChargedProjectiles,
                [&[1], stack].concat(),
            ),
            (
                DataComponentType::Container,
                [&[3, 0], stack, &[0]].concat(),
            ),
        ]
    };
    let body = holder(1, &holders(&plain));
    let expected = holder(i32::try_from(other).unwrap(), &holders(&disc));
    let sent = run.down(Phase::Game, source::SET_CURSOR_ITEM, &body);
    assert_eq!(sent, [(target::SET_CURSOR_ITEM, expected)]);
}

#[test]
fn a_block_entity_with_the_new_disc_names_the_disc_13() {
    let mut run = Run::new();
    let nbt = [
        &[0x0a, 0x08, 0, 2][..],
        b"id",
        &[
            0,
            u8::try_from(b"minecraft:music_disc_lava_chicken".len()).unwrap(),
        ],
        b"minecraft:music_disc_lava_chicken",
        &[0],
    ]
    .concat();
    let body = [
        vec![0; 8],
        var_int(0),
        var_int(0),
        var_int(1),
        vec![0, 0, 64],
        var_int(0),
        nbt,
        vec![0; 8],
    ]
    .concat();
    let sent = run.down(Phase::Game, source::LEVEL_CHUNK_WITH_LIGHT, &body);
    let [(_, body)] = sent.as_slice() else {
        panic!("one packet")
    };
    assert!(contains(body, b"minecraft:music_disc_13"));
    assert!(!contains(body, b"lava_chicken"));
}

#[test]
fn an_answer_of_known_packs_goes_up_as_an_empty_list() {
    let pack = [string("minecraft"), string("core"), string("1.21.6")].concat();
    for count in [0_usize, 1, 64] {
        let mut run = Run::new();
        let body = [var_int(i32::try_from(count).unwrap()), pack.repeat(count)].concat();
        let sent = run.up(Phase::Configuration, older::SELECT_KNOWN_PACKS, &body);
        assert_eq!(
            sent,
            vec![(newer::SELECT_KNOWN_PACKS, var_int(0))],
            "{count}"
        );
        assert_eq!(run.session.counters.pruned, u64::try_from(count).unwrap());
    }
}

const NEW_DISC: &str = "minecraft:music_disc_lava_chicken";
const DISC_13: &str = "minecraft:music_disc_13";
const LEVEL_PARTICLES_HEAD: usize = 46;

fn newer_id(registry: &str, key: &str) -> i32 {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/772/registries.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let registries: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let at = registries[registry].iter().position(|other| other == key);
    i32::try_from(at.unwrap()).unwrap()
}

fn nbt(tag: &NbtTag) -> Vec<u8> {
    let mut out = Vec::new();
    tag.encode(&mut out).unwrap();
    out
}

fn hover_item(id: &str) -> NbtTag {
    let mut hover = NbtCompound::new();
    hover.put_string("action", "show_item".to_string());
    hover.put_string("id", id.to_string());
    hover.put("count", NbtTag::Int(1));
    hover.put("components", NbtTag::Compound(NbtCompound::new()));
    let mut text = NbtCompound::new();
    text.put_string("text", "x".to_string());
    text.put("hover_event", NbtTag::Compound(hover));
    NbtTag::Compound(text)
}

#[test]
fn a_hover_of_the_new_disc_takes_the_disc_13_without_the_default_patch() {
    let carriers: [(&str, i32, i32, &[u8]); 4] = [
        (
            "system_chat",
            source::SYSTEM_CHAT,
            target::SYSTEM_CHAT,
            &[0],
        ),
        (
            "set_action_bar_text",
            source::SET_ACTION_BAR_TEXT,
            target::SET_ACTION_BAR_TEXT,
            &[],
        ),
        (
            "set_title_text",
            source::SET_TITLE_TEXT,
            target::SET_TITLE_TEXT,
            &[],
        ),
        (
            "set_subtitle_text",
            source::SET_SUBTITLE_TEXT,
            target::SET_SUBTITLE_TEXT,
            &[],
        ),
    ];
    for (name, packet, translated, suffix) in carriers {
        let mut run = Run::new();
        let body = [nbt(&hover_item(NEW_DISC)), suffix.to_vec()].concat();
        let sent = run.down(Phase::Game, packet, &body);
        let want = [nbt(&hover_item(DISC_13)), suffix.to_vec()].concat();
        assert_eq!(sent, [(translated, want)], "{name}");
        assert_eq!(run.session.counters.degraded, 0, "{name}");
    }
}

#[test]
fn a_jukebox_song_of_the_new_sound_takes_the_direct_sound() {
    let song = |sound: NbtTag| {
        let mut body = NbtCompound::new();
        body.put("sound_event", sound);
        body.put("length_in_seconds", NbtTag::Float(1.0));
        body.put("comparator_output", NbtTag::Int(1));
        NbtTag::Compound(body)
    };
    let packet = |sound: NbtTag| {
        let mut out = Vec::new();
        ClientboundRegistryData {
            registry: ResourceLocation::new_static("minecraft:jukebox_song").unwrap(),
            entries: vec![Entry {
                id: ResourceLocation::new_static("minecraft:lava_chicken").unwrap(),
                data: Some(Cow::Owned(song(sound))),
            }],
        }
        .encode(&mut out)
        .unwrap();
        out
    };
    let mut direct = NbtCompound::new();
    direct.put_string("sound_id", "minecraft:music_disc.lava_chicken".to_string());
    let mut run = Run::new();
    let sent = run.down(
        Phase::Configuration,
        configuration::REGISTRY_DATA,
        &packet(NbtTag::from("minecraft:music_disc.lava_chicken")),
    );
    assert_eq!(
        sent,
        [(
            target_configuration::REGISTRY_DATA,
            packet(NbtTag::Compound(direct))
        )]
    );
}

#[test]
fn a_tag_of_items_loses_the_new_disc_and_keeps_the_ids_of_the_others() {
    let new_disc = newer_id("minecraft:item", NEW_DISC);
    let stone = newer_id("minecraft:item", "minecraft:stone");
    let tags = |entries: &[i32]| {
        let mut out = Vec::new();
        ClientboundUpdateTags {
            registries: vec![RegistryTags {
                registry: ResourceLocation::new_static("minecraft:item").unwrap(),
                tags: vec![TagGroup {
                    name: ResourceLocation::new_static("minecraft:music_discs").unwrap(),
                    entries: entries.iter().map(|id| VarInt(*id)).collect(),
                }],
            }],
        }
        .encode(&mut out)
        .unwrap();
        out
    };
    let mut run = Run::new();
    let mapped = i32::try_from(
        run.hop
            .down
            .item
            .get(u32::try_from(stone).unwrap())
            .unwrap(),
    )
    .unwrap();
    let sent = run.down(
        Phase::Configuration,
        configuration::UPDATE_TAGS,
        &tags(&[new_disc, stone]),
    );
    let [(_, body)] = sent.as_slice() else {
        panic!("one packet")
    };
    assert_eq!(body, &tags(&[mapped]));
    assert_eq!(run.session.counters.pruned, 1);
}

#[test]
fn the_new_disc_and_the_disc_13_of_a_stat_type_sum_in_one_entry() {
    let new_disc = newer_id("minecraft:item", NEW_DISC);
    let disc_13 = newer_id("minecraft:item", DISC_13);
    let used = newer_id("minecraft:stat_type", "minecraft:used");
    let stats = |entries: &[(i32, i32)]| {
        let mut out = var_int(i32::try_from(entries.len()).unwrap());
        for (item, amount) in entries {
            out.extend([var_int(used), var_int(*item), var_int(*amount)].concat());
        }
        out
    };
    let mut run = Run::new();
    let mapped = i32::try_from(
        run.hop
            .down
            .item
            .get(u32::try_from(disc_13).unwrap())
            .unwrap(),
    )
    .unwrap();
    let sent = run.down(
        Phase::Game,
        source::AWARD_STATS,
        &stats(&[(new_disc, 2), (disc_13, 3)]),
    );
    let [(_, body)] = sent.as_slice() else {
        panic!("one packet")
    };
    assert_eq!(body, &stats(&[(mapped, 5)]));
}

fn new_disc_stack(run: &Run) -> (Vec<u8>, i32) {
    let new_disc = newer_id("minecraft:item", NEW_DISC);
    let target = i32::try_from(
        run.hop
            .down
            .item
            .get(u32::try_from(new_disc).unwrap())
            .unwrap(),
    )
    .unwrap();
    let stack = [var_int(1), var_int(new_disc), var_int(0), var_int(0)].concat();
    (stack, target)
}

fn assert_disc_13_stack(body: &[u8], offset: usize, target: i32) {
    let head = [var_int(1), var_int(target), var_int(1), var_int(0)].concat();
    let at = body.get(offset..).unwrap();
    assert!(at.starts_with(&head), "{body:?}");
}

#[test]
fn a_particle_and_an_entity_data_stack_of_the_new_disc_take_the_disc_13() {
    let mut run = Run::new();
    let (stack, target) = new_disc_stack(&run);

    let item_particle = var_int(newer_id("minecraft:particle_type", "minecraft:item"));
    let body = [
        vec![0; LEVEL_PARTICLES_HEAD],
        item_particle.clone(),
        stack.clone(),
    ]
    .concat();
    let sent = run.down(Phase::Game, source::LEVEL_PARTICLES, &body);
    let [(_, got)] = sent.as_slice() else {
        panic!("one packet")
    };
    assert_eq!(&got[..LEVEL_PARTICLES_HEAD], &[0; LEVEL_PARTICLES_HEAD]);
    let at = LEVEL_PARTICLES_HEAD + item_particle.len();
    assert_eq!(&got[LEVEL_PARTICLES_HEAD..at], &item_particle[..]);
    assert_disc_13_stack(got, at, target);
    assert_eq!(got.last(), Some(&2));

    let serializer = (0..64)
        .find(|id| ENTITY_DATA_772.value(*id) == Some(EntityDataValue::Id(IdValue::Stack)))
        .unwrap();
    let body = [var_int(1), vec![0], var_int(serializer), stack, vec![0xff]].concat();
    let sent = run.down(Phase::Game, source::SET_ENTITY_DATA, &body);
    let [(_, got)] = sent.as_slice() else {
        panic!("one packet")
    };
    let prefix = [var_int(1), vec![0], var_int(serializer)].concat();
    assert!(got.starts_with(&prefix));
    assert_disc_13_stack(got, prefix.len(), target);
    assert_eq!(&got[got.len() - 2..], &[2, 0xff]);
}

#[test]
fn an_explosion_with_the_new_sound_takes_the_direct_sound() {
    let mut run = Run::new();
    let id = (0..4096)
        .find(|id| run.hop.down.sound_event.get(*id).is_none())
        .unwrap();
    let particle = var_int(newer_id("minecraft:particle_type", "minecraft:poof"));
    let center = vec![0; EXPLOSION_CENTER_BYTES];
    let body = [
        center.clone(),
        vec![0],
        particle.clone(),
        var_int(i32::try_from(id).unwrap() + 1),
    ]
    .concat();
    let sent = run.down(Phase::Game, source::EXPLODE, &body);
    let want = [
        center,
        vec![0],
        particle,
        var_int(0),
        string("minecraft:music_disc.lava_chicken"),
        vec![0],
    ]
    .concat();
    let [(_, got)] = sent.as_slice() else {
        panic!("one packet")
    };
    assert_eq!(got, &want);
}
