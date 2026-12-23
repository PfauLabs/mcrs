use crate::driver::down;
use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{DirectWidth, WireContainer};
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Domain, Frame, HopContext, Phase, Records, Registry, Remap, Schema, SessionState,
    Settings,
};

use crate::capture::{Record, capture, records, split};
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_source;

const OVERWORLD_MIN_Y: i32 = -64;
const FIRST_BED_STATE: u32 = 1931;
const POTENT_SULFUR_BLOCK: u32 = 999;
const POTENT_SULFUR_ENTITY: i32 = 48;
const BED_ENTITY: i32 = 25;
const EMPTY_COMPOUND: [u8; 2] = [0x0a, 0x00];
const END_TAG: u8 = 0;
const LIGHT: [u8; 3] = [7, 8, 9];

struct Session {
    hop: HopContext,
    state: SessionState,
}

type Packets = Vec<(i32, Vec<u8>)>;

fn schema(protocol: i32) -> Schema {
    Schema::of(protocol).unwrap()
}

impl Session {
    fn new() -> Self {
        Self {
            hop: HopContext::new(schema(776), schema(775)).unwrap(),
            state: SessionState::new(Settings::default(), schema(776), schema(775)).unwrap(),
        }
    }

    fn send(&mut self, phase: Phase, id: i32, body: &[u8]) -> Packets {
        let mut buf = Vec::new();
        let translated = down(
            &self.hop,
            &mut self.state,
            phase,
            Frame { id, body },
            &mut Records {
                buf: &mut buf,
                edits: &mut Edits::default(),
            },
        )
        .unwrap();
        match translated {
            Translated::Unchanged => vec![(id, body.to_vec())],
            Translated::Written => {
                let mut rest = buf.as_slice();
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
        }
    }

    fn in_overworld() -> Self {
        let mut session = Self::new();
        for Record { phase, id, body } in capture(776) {
            if phase == Phase::Configuration {
                session.send(phase, id, &body);
            }
        }
        for Record { phase, id, body } in records("776-play.cap") {
            if id == clientbound_source::play_clientbound::LOGIN {
                session.send(phase, id, &body);
            }
        }
        session.state.counters = Counters::default();
        assert_eq!(session.state.dimensions.level_min_y, Some(OVERWORLD_MIN_Y));
        session
    }

    fn states(&self) -> &Remap {
        &self.hop.down.block_state
    }

    fn entity_types(&self) -> Remap {
        let registry = Registry::named("minecraft:block_entity_type").unwrap();
        Remap::new(self.hop.newer, self.hop.older, Domain::Registry(registry)).unwrap()
    }
}

fn var_int(out: &mut Vec<u8>, value: i32) {
    let mut value = value as u32;
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn var_long(out: &mut Vec<u8>, value: i64) {
    let mut value = value as u64;
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

const BED_CELL: usize = 0x123;

fn section(palette: [u16; 2], bed_cell: Option<usize>) -> Vec<u8> {
    let mut out = vec![0, 1, 0, 0, 4];
    var_int(&mut out, 2);
    for id in palette {
        var_int(&mut out, i32::from(id));
    }
    let mut longs = [0u64; 256];
    if let Some(cell) = bed_cell {
        longs[cell / 16] |= 1 << ((cell % 16) * 4);
    }
    for long in longs {
        out.extend_from_slice(&long.to_be_bytes());
    }
    out.extend_from_slice(&[0, 0]);
    out
}

fn chunk(sections: &[Vec<u8>], entities: &[(u8, i16, i32, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&5i32.to_be_bytes());
    out.extend_from_slice(&(-6i32).to_be_bytes());
    var_int(&mut out, 0);
    let data: Vec<u8> = sections.concat();
    var_int(&mut out, i32::try_from(data.len()).unwrap());
    out.extend_from_slice(&data);
    var_int(&mut out, i32::try_from(entities.len()).unwrap());
    for (packed, y, kind, nbt) in entities {
        out.push(*packed);
        out.extend_from_slice(&y.to_be_bytes());
        var_int(&mut out, *kind);
        out.extend_from_slice(nbt);
    }
    out.extend_from_slice(&LIGHT);
    out
}

fn position(x: i64, y: i64, z: i64) -> [u8; 8] {
    (((x & 0x3ff_ffff) << 38) | ((z & 0x3ff_ffff) << 12) | (y & 0xfff)).to_be_bytes()
}

fn block_entity_data(x: i64, y: i64, z: i64, kind: i32, nbt: &[u8]) -> Vec<u8> {
    let mut out = position(x, y, z).to_vec();
    var_int(&mut out, kind);
    out.extend_from_slice(nbt);
    out
}

fn air_and_bed(session: &Session) -> ([u16; 2], [u16; 2]) {
    let mapped = |id: u32| u16::try_from(session.states().map(id).unwrap()).unwrap();
    (
        [0, u16::try_from(FIRST_BED_STATE).unwrap()],
        [mapped(0), mapped(FIRST_BED_STATE)],
    )
}

#[test]
fn a_bed_in_a_section_gets_a_block_entity_with_the_world_height() {
    let mut session = Session::in_overworld();
    let (from, to) = air_and_bed(&session);
    let input = chunk(&[section(from, None), section(from, Some(BED_CELL))], &[]);
    let expected = chunk(
        &[section(to, None), section(to, Some(BED_CELL))],
        &[(0x32, -64 + 16 + 1, BED_ENTITY, &[END_TAG])],
    );
    let got = session.send(
        Phase::Game,
        clientbound_source::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        &input,
    );
    assert_eq!(
        got,
        [(
            clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            expected
        )]
    );
}

#[test]
fn a_source_only_block_entity_leaves_the_chunk_and_is_counted() {
    let mut session = Session::in_overworld();
    let (from, to) = air_and_bed(&session);
    let input = chunk(
        &[section(from, None)],
        &[
            (0x11, 3, POTENT_SULFUR_ENTITY, &[END_TAG]),
            (0x22, 4, POTENT_SULFUR_ENTITY, &EMPTY_COMPOUND),
        ],
    );
    let got = session.send(
        Phase::Game,
        clientbound_source::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        &input,
    );
    assert_eq!(
        got,
        [(
            clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            chunk(&[section(to, None)], &[])
        )]
    );
    assert_eq!(session.state.counters.degraded, 2);
}

#[test]
fn a_block_entity_of_a_shared_type_keeps_its_data() {
    let mut session = Session::in_overworld();
    let (from, to) = air_and_bed(&session);
    let types = session.entity_types();
    let kind = 7;
    let mapped = i32::try_from(types.get(u32::try_from(kind).unwrap()).unwrap()).unwrap();
    let input = chunk(&[section(from, None)], &[(0x45, 9, kind, &EMPTY_COMPOUND)]);
    let got = session.send(
        Phase::Game,
        clientbound_source::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        &input,
    );
    assert_eq!(
        got,
        [(
            clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            chunk(&[section(to, None)], &[(0x45, 9, mapped, &EMPTY_COMPOUND)])
        )]
    );
}

#[test]
fn block_entity_data_of_a_source_only_type_is_dropped() {
    let mut session = Session::in_overworld();
    let body = block_entity_data(1, 2, 3, POTENT_SULFUR_ENTITY, &EMPTY_COMPOUND);
    assert!(
        session
            .send(
                Phase::Game,
                clientbound_source::play_clientbound::BLOCK_ENTITY_DATA,
                &body
            )
            .is_empty()
    );
    assert_eq!(session.state.counters.dropped, 1);
}

#[test]
fn a_block_update_to_a_bed_is_followed_by_an_empty_block_entity() {
    let mut session = Session::in_overworld();
    let (from, to) = air_and_bed(&session);
    let mut body = position(-3, 70, 11).to_vec();
    var_int(&mut body, i32::from(from[1]));
    let mut mapped = position(-3, 70, 11).to_vec();
    var_int(&mut mapped, i32::from(to[1]));
    assert_eq!(
        session.send(
            Phase::Game,
            clientbound_source::play_clientbound::BLOCK_UPDATE,
            &body
        ),
        [
            (clientbound_target::play_clientbound::BLOCK_UPDATE, mapped),
            (
                clientbound_target::play_clientbound::BLOCK_ENTITY_DATA,
                block_entity_data(-3, 70, 11, BED_ENTITY, &EMPTY_COMPOUND)
            ),
        ]
    );
}

#[test]
fn a_section_update_sends_one_block_entity_for_each_bed_in_entry_order() {
    let mut session = Session::in_overworld();
    let (from, to) = air_and_bed(&session);
    let entry =
        |state: u16, x: i64, y: i64, z: i64| (i64::from(state) << 12) | (x << 8) | (z << 4) | y;
    let entries = [
        entry(from[1], 3, 1, 2),
        entry(from[0], 4, 4, 4),
        entry(from[1] + 1, 15, 0, 15),
    ];
    let section_pos: i64 = (1 << 42) | (2 << 20) | 3;
    let build = |entries: &[i64]| {
        let mut body = section_pos.to_be_bytes().to_vec();
        var_int(&mut body, i32::try_from(entries.len()).unwrap());
        for entry in entries {
            var_long(&mut body, *entry);
        }
        body
    };
    let mapped_beds = to[1] + 1;
    let mapped_second =
        u16::try_from(session.states().map(u32::from(from[1] + 1)).unwrap()).unwrap();
    assert_eq!(mapped_beds, mapped_second.max(mapped_beds));
    let expected_entries = [
        entry(to[1], 3, 1, 2),
        entry(to[0], 4, 4, 4),
        entry(mapped_second, 15, 0, 15),
    ];
    assert_eq!(
        session.send(
            Phase::Game,
            clientbound_source::play_clientbound::SECTION_BLOCKS_UPDATE,
            &build(&entries)
        ),
        [
            (
                clientbound_target::play_clientbound::SECTION_BLOCKS_UPDATE,
                build(&expected_entries)
            ),
            (
                clientbound_target::play_clientbound::BLOCK_ENTITY_DATA,
                block_entity_data(16 + 3, 3 * 16 + 1, 32 + 2, BED_ENTITY, &EMPTY_COMPOUND)
            ),
            (
                clientbound_target::play_clientbound::BLOCK_ENTITY_DATA,
                block_entity_data(16 + 15, 3 * 16, 32 + 15, BED_ENTITY, &EMPTY_COMPOUND)
            ),
        ]
    );
}

#[test]
fn a_block_event_of_a_source_only_block_is_dropped_and_others_map() {
    let mut session = Session::in_overworld();
    let event = |block: u32| {
        let mut body = position(1, 2, 3).to_vec();
        body.extend_from_slice(&[1, 2]);
        var_int(&mut body, i32::try_from(block).unwrap());
        body
    };
    assert!(
        session
            .send(
                Phase::Game,
                clientbound_source::play_clientbound::BLOCK_EVENT,
                &event(POTENT_SULFUR_BLOCK)
            )
            .is_empty()
    );
    assert_eq!(session.state.counters.dropped, 1);
    let block = 100;
    let mapped = session.hop.down.block.map(block).unwrap();
    assert_eq!(
        session.send(
            Phase::Game,
            clientbound_source::play_clientbound::BLOCK_EVENT,
            &event(block)
        ),
        [(
            clientbound_target::play_clientbound::BLOCK_EVENT,
            event(mapped)
        )]
    );
}

#[test]
fn level_events_map_their_id_or_their_block_state() {
    let mut session = Session::in_overworld();
    let (from, to) = air_and_bed(&session);
    let event = |id: i32, data: i32| {
        let mut body = id.to_be_bytes().to_vec();
        body.extend_from_slice(&position(1, 2, 3));
        body.extend_from_slice(&data.to_be_bytes());
        body.push(0);
        body
    };
    let cases = [
        (1052, 0, 1045, 0),
        (2001, i32::from(from[1]), 2001, i32::from(to[1])),
        (3008, i32::from(from[1]), 3008, i32::from(to[1])),
        (1000, 55, 1000, 55),
    ];
    for (id, data, mapped_id, mapped_data) in cases {
        assert_eq!(
            session.send(
                Phase::Game,
                clientbound_source::play_clientbound::LEVEL_EVENT,
                &event(id, data)
            ),
            [(
                clientbound_target::play_clientbound::LEVEL_EVENT,
                event(mapped_id, mapped_data)
            )],
            "event {id}"
        );
    }
}

struct Parsed {
    heightmaps: Vec<u8>,
    cells: Vec<Vec<u16>>,
    biomes: Vec<Vec<u8>>,
    entities: Vec<(u8, i16, i32, Vec<u8>)>,
    light: Vec<u8>,
}

fn read_var_int(input: &mut &[u8]) -> i32 {
    VarInt::decode(input).unwrap().0
}

fn parse(body: &[u8]) -> Parsed {
    let mut input = body;
    let total = input.len();
    input = &input[8..];
    let heightmaps_start = input;
    for _ in 0..read_var_int(&mut input) {
        read_var_int(&mut input);
        let longs = usize::try_from(read_var_int(&mut input)).unwrap();
        input = &input[longs * 8..];
    }
    let heightmaps = heightmaps_start[..heightmaps_start.len() - input.len()].to_vec();
    let length = usize::try_from(read_var_int(&mut input)).unwrap();
    let (mut data, rest) = input.split_at_checked(length).unwrap();
    input = rest;
    let (mut cells, mut biomes) = (Vec::new(), Vec::new());
    while !data.is_empty() {
        data = &data[4..];
        let blocks = WireContainer::read::<Blocks>(&mut data, DirectWidth::Declared).unwrap();
        let mut unpacked = vec![0u16; 4096];
        blocks.unpack(&mut unpacked).unwrap();
        cells.push(unpacked);
        let before = data;
        WireContainer::read::<NoiseBiomes>(&mut data, DirectWidth::Declared).unwrap();
        biomes.push(before[..before.len() - data.len()].to_vec());
    }
    let mut entities = Vec::new();
    for _ in 0..read_var_int(&mut input) {
        let packed = input[0];
        let y = i16::from_be_bytes([input[1], input[2]]);
        input = &input[3..];
        let kind = read_var_int(&mut input);
        let before = input;
        if input[0] == END_TAG {
            input = &input[1..];
        } else {
            without_nbt_budget(|| NbtCompound::decode(&mut input)).unwrap();
        }
        entities.push((
            packed,
            y,
            kind,
            before[..before.len() - input.len()].to_vec(),
        ));
    }
    assert!(total > input.len());
    Parsed {
        heightmaps,
        cells,
        biomes,
        entities,
        light: input.to_vec(),
    }
}

#[test]
fn the_chunks_of_a_26_2_capture_decode_by_the_26_1_section_layout() {
    let mut session = Session::in_overworld();
    let mut chunks = 0;
    let mut other = 0;
    for Record { phase, id, body } in records("776-play.cap") {
        let got = session.send(phase, id, &body);
        if id != clientbound_source::play_clientbound::LEVEL_CHUNK_WITH_LIGHT
            || phase != Phase::Game
        {
            other += usize::from(phase == Phase::Game);
            continue;
        }
        chunks += 1;
        let [(out_id, out_body)] = got.as_slice() else {
            panic!("one chunk packet");
        };
        assert_eq!(
            *out_id,
            clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT
        );
        let (old, new) = (parse(&body), parse(out_body));
        assert_eq!(new.heightmaps, old.heightmaps);
        assert_eq!(new.biomes, old.biomes);
        assert_eq!(new.light, old.light);
        assert_eq!(new.cells.len(), old.cells.len());
        for (new, old) in new.cells.iter().zip(&old.cells) {
            let expected: Vec<u16> = old
                .iter()
                .map(|id| u16::try_from(session.states().get(u32::from(*id)).unwrap()).unwrap())
                .collect();
            assert_eq!(*new, expected);
        }
        let types = session.entity_types();
        assert_eq!(new.entities.len(), old.entities.len());
        for (new, old) in new.entities.iter().zip(&old.entities) {
            assert_eq!((new.0, new.1), (old.0, old.1));
            assert_eq!(
                u32::try_from(new.2).unwrap(),
                types.get(u32::try_from(old.2).unwrap()).unwrap()
            );
        }
    }
    assert_eq!(chunks, 4);
    assert!(other > 0);
}
