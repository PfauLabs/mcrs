use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::configuration_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v772::configuration_serverbound as newer;
use mcrs_minecraft_protocol_translation_771::HOP;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx};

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
}

impl Run {
    fn new() -> Self {
        Self {
            hop: HopContext::new(schema(772), schema(771)).unwrap(),
            session: SessionState::new(Settings::default(), schema(772), schema(771)).unwrap(),
        }
    }

    fn down(&mut self, phase: Phase, id: i32, body: &[u8]) -> Vec<(i32, Vec<u8>)> {
        let mut buf = Vec::new();
        let translated = rules::down(
            &HOP,
            &mut Ctx {
                hop: &self.hop,
                session: &mut self.session,
                state: &mut (),
                out: Records { buf: &mut buf },
            },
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
            &mut Ctx {
                hop: &self.hop,
                session: &mut self.session,
                state: &mut (),
                out: Records { buf: &mut buf },
            },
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

#[test]
fn a_stack_of_the_new_disc_takes_the_disc_13_and_the_rare_rarity() {
    let mut run = Run::new();
    let mut twins = std::collections::BTreeMap::new();
    let mut disc = None;
    for id in 0..4096 {
        if let Some(target) = run.hop.down.item.get(id) {
            if twins.insert(target, id).is_some() {
                disc = Some((id, target));
            }
        }
    }
    let (id, target) = disc.unwrap();
    let body = [
        var_int(1),
        var_int(i32::try_from(id).unwrap()),
        var_int(0),
        var_int(0),
    ]
    .concat();
    let sent = run.down(Phase::Game, source::SET_CURSOR_ITEM, &body);
    let [(_, body)] = sent.as_slice() else {
        panic!("one packet")
    };
    let head = [
        var_int(1),
        var_int(i32::try_from(target).unwrap()),
        var_int(1),
        var_int(0),
    ]
    .concat();
    assert!(body.starts_with(&head), "{body:?} {head:?}");
    assert_eq!(body.last(), Some(&2));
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
