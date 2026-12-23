use std::collections::BTreeMap;
use std::sync::LazyLock;

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::frame::{PacketFrame, Translated};
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{Hop, Session, down, session_down, up};
use mcrs_minecraft_protocol_translation_core::{
    Counters, Malformed, Phase, Settings, TranslateError,
};

const MAGIC: &[u8] = b"MCRSCAP\x01";
const HEADER: usize = 18;
const STATES: [&str; 5] = ["handshake", "status", "login", "configuration", "play"];

pub(crate) struct Record {
    pub(crate) clientbound: bool,
    pub(crate) state: usize,
    pub(crate) packet: Vec<u8>,
}

pub(crate) static CAPTURE: LazyLock<Vec<Record>> = LazyLock::new(|| {
    let bytes = std::fs::read(std::path::Path::new(
        "tests/fixtures/778-empty-known-packs.cap",
    ))
    .unwrap();
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    let mut records = Vec::new();
    while !rest.is_empty() {
        let (head, tail) = rest.split_at(HEADER);
        let length = u32::from_be_bytes(head[14..18].try_into().unwrap()) as usize;
        let (packet, tail) = tail.split_at(length);
        rest = tail;
        records.push(Record {
            clientbound: head[8] == 1,
            state: usize::from(head[9]),
            packet: packet.to_vec(),
        });
    }
    records
});

static TARGET_TABLES: LazyLock<BTreeMap<String, Vec<String>>> = LazyLock::new(|| {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/776/packets.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
});

pub(crate) fn split(packet: &[u8]) -> (i32, &[u8]) {
    let mut body = packet;
    let id = VarInt::decode(&mut body).unwrap().0;
    (id, body)
}

pub(crate) fn records_of(records: &[u8]) -> Vec<&[u8]> {
    let mut rest = records;
    let mut packets = Vec::new();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let (packet, tail) = tail.split_at(u32::from_be_bytes(*length) as usize);
        packets.push(packet);
        rest = tail;
    }
    packets
}

struct Replay {
    translated: Vec<(usize, Vec<u8>)>,
    clientbound: usize,
    unanswered_known_packs: usize,
    rewritten_known_packs: usize,
    counters: Counters,
}

fn replay() -> Replay {
    let route = Hop::V776.route();
    let mut queue = Hop::V776.session(Settings::default()).unwrap();
    let mut writer = Hop::V776.session(Settings::default()).unwrap();
    let mut buffers = TranslationBuffers::default();
    let mut result = Replay {
        translated: Vec::new(),
        clientbound: 0,
        unanswered_known_packs: 0,
        rewritten_known_packs: 0,
        counters: Counters::default(),
    };
    for record in CAPTURE.iter().filter(|record| record.state >= 2) {
        let (id, body) = split(&record.packet);
        if !record.clientbound {
            if record.state == 3
                && id == serverbound_v778::configuration_serverbound::SELECT_KNOWN_PACKS
            {
                result.rewritten_known_packs +=
                    select_known_packs(route, &mut queue, body, &mut buffers);
            } else {
                result.unanswered_known_packs += 1;
            }
            continue;
        }
        result.clientbound += 1;
        let mut queued = BytesMut::new();
        let packets: Vec<Vec<u8>> =
            match down(route, &mut queue, &record.packet, &mut queued, &mut buffers).unwrap() {
                Translated::Unchanged => vec![record.packet.clone()],
                Translated::Written => records_of(&queued)
                    .into_iter()
                    .map(<[u8]>::to_vec)
                    .collect(),
            };
        for packet in packets {
            let mut sent = BytesMut::new();
            match session_down(route, &mut writer, &packet, &mut sent, &mut buffers).unwrap() {
                Translated::Unchanged => result.translated.push((record.state, packet)),
                Translated::Written => result.translated.extend(
                    records_of(&sent)
                        .into_iter()
                        .map(|packet| (record.state, packet.to_vec())),
                ),
            }
        }
    }
    let (queued, written) = (queue.shared.counters, writer.shared.counters);
    result.counters = Counters {
        dropped: queued.dropped + written.dropped,
        degraded: queued.degraded + written.degraded,
        pruned: queued.pruned + written.pruned,
        ..Counters::default()
    };
    result
}

fn select_known_packs(
    route: &[mcrs_minecraft_protocol_translation::HopRules],
    queue: &mut Session,
    body: &[u8],
    buffers: &mut TranslationBuffers,
) -> usize {
    assert_eq!(queue.shared.phase, Phase::Configuration);
    let frame = PacketFrame {
        id: serverbound_v776::configuration_serverbound::SELECT_KNOWN_PACKS,
        body: Bytes::copy_from_slice(body),
    };
    let mut out = Vec::new();
    assert_eq!(
        up(route, queue, &frame, &mut out, buffers).unwrap(),
        Translated::Written
    );
    assert_eq!(out.len(), 1);
    assert_eq!(
        out[0].id,
        serverbound_v778::configuration_serverbound::SELECT_KNOWN_PACKS
    );
    assert_eq!(&out[0].body[..], &[0], "the hop answers with an empty list");
    1
}

fn string(text: &str) -> Vec<u8> {
    [
        vec![u8::try_from(text.len()).unwrap()],
        text.as_bytes().to_vec(),
    ]
    .concat()
}

fn configuration_session() -> Session {
    let route = Hop::V776.route();
    let mut queue = Hop::V776.session(Settings::default()).unwrap();
    let login_finished = [vec![
        clientbound_v778::login_clientbound::LOGIN_FINISHED as u8,
    ]]
    .concat();
    down(
        route,
        &mut queue,
        &login_finished,
        &mut BytesMut::new(),
        &mut TranslationBuffers::default(),
    )
    .unwrap();
    queue
}

#[test]
fn a_vanilla_known_pack_answer_becomes_an_empty_list() {
    let mut queue = configuration_session();
    let body = [vec![1], string("minecraft"), string("core"), string("26.2")].concat();
    assert_eq!(
        select_known_packs(
            Hop::V776.route(),
            &mut queue,
            &body,
            &mut TranslationBuffers::default()
        ),
        1
    );
}

#[test]
fn a_dimension_type_entry_without_data_is_a_malformed_body() {
    let mut queue = configuration_session();
    let body = [
        vec![clientbound_v778::configuration_clientbound::REGISTRY_DATA as u8],
        string("minecraft:dimension_type"),
        vec![1],
        string("minecraft:overworld"),
        vec![0],
    ]
    .concat();
    let error = down(
        Hop::V776.route(),
        &mut queue,
        &body,
        &mut BytesMut::new(),
        &mut TranslationBuffers::default(),
    )
    .unwrap_err();
    assert_eq!(error, TranslateError::Malformed(Malformed::Body));
}

#[test]
fn a_26_4_session_with_full_registry_data_translates_down_to_26_2() {
    let replay = replay();
    assert_eq!(replay.rewritten_known_packs, 1);

    let mut chunks = Vec::new();
    let mut registries = 0;
    for (state, packet) in &replay.translated {
        let (id, body) = split(packet);
        let table = &TARGET_TABLES[&format!("{}/clientbound", STATES[*state])];
        let name = table
            .get(usize::try_from(id).unwrap())
            .unwrap_or_else(|| panic!("id {id} of {} is not in the 26.2 table", STATES[*state]));
        match name.as_str() {
            "minecraft:registry_data" => {
                let mut input = body;
                let data = ClientboundRegistryData::decode(&mut input).unwrap();
                assert!(input.is_empty());
                assert!(data.entries.iter().all(|entry| entry.data.is_some()));
                registries += 1;
            }
            "minecraft:level_chunk_with_light" => {
                chunks.push(body[..8].to_vec());
            }
            _ => {}
        }
    }
    assert_eq!(replay.clientbound, 112);
    assert_eq!(replay.translated.len(), 109);
    assert_eq!(
        (
            replay.counters.dropped,
            replay.counters.degraded,
            replay.counters.pruned
        ),
        (1, 0, 7)
    );
    assert!(registries >= 20, "registries: {registries}");
    let sources: Vec<Vec<u8>> = CAPTURE
        .iter()
        .filter(|record| record.clientbound && record.state == 4)
        .map(|record| split(&record.packet))
        .filter(|(id, _)| *id == clientbound_v778::play_clientbound::LEVEL_CHUNK_WITH_LIGHT)
        .map(|(_, body)| body[..8].to_vec())
        .collect();
    assert_eq!(sources.len(), 3);
    assert_eq!(chunks, sources, "each chunk translates, in order");
}
