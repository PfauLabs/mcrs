use mcrs_minecraft_item_shape::{SHAPES_777, ShapeTable};
use mcrs_minecraft_item_stack_wire::{add_lengths, strip_lengths};
use mcrs_minecraft_protocol::nbt::Budget;
use std::collections::BTreeMap;

use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::record_packets;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{Hop, Selector, Session, down, session_down};
use mcrs_minecraft_protocol_translation_776::{HOP, State};
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_fixtures::translate_hop_down;
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx};
use mcrs_minecraft_wire::{Decode, Encode, VarInt};

pub type Packet = (i32, Vec<u8>);

pub fn hop_down(
    hop: &HopContext,
    session: &mut SessionState,
    state: &mut State,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
    rebuilt: &mut Vec<u8>,
) -> Result<Translated, TranslateError> {
    translate_hop_down(
        &HOP,
        &mut Ctx::new(hop, session, state, out, rebuilt),
        phase,
        frame,
    )
}

pub fn hop_up(
    hop: &HopContext,
    session: &mut SessionState,
    state: &mut State,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
    rebuilt: &mut Vec<u8>,
) -> Result<Translated, TranslateError> {
    rules::up(
        &HOP,
        &mut Ctx::new(hop, session, state, out, rebuilt),
        phase,
        frame,
    )
}

pub fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/registries.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let registries: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let at = registries[registry].iter().position(|other| other == key);
    i32::try_from(at.unwrap()).unwrap()
}

pub fn packet(id: i32, body: &impl Encode) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(id).encode(&mut bytes).unwrap();
    body.encode(&mut bytes).unwrap();
    bytes
}

pub fn bare(id: i32) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(id).encode(&mut bytes).unwrap();
    bytes
}

pub struct Driver {
    queue: Session,
    writer: Session,
    buffers: TranslationBuffers,
}

impl Driver {
    pub fn configuration() -> Self {
        let session = || Selector::default().session(Hop::V776).unwrap();
        let mut driver = Self {
            queue: session(),
            writer: session(),
            buffers: TranslationBuffers::default(),
        };
        driver
            .send(&bare(clientbound_v777::login_clientbound::LOGIN_FINISHED))
            .unwrap();
        driver
    }

    pub fn play() -> Self {
        let mut driver = Self::configuration();
        driver
            .send(&bare(
                clientbound_v778::configuration_clientbound::FINISH_CONFIGURATION,
            ))
            .unwrap();
        driver
    }

    pub fn degraded(&self) -> u64 {
        self.queue.shared.counters.degraded + self.writer.shared.counters.degraded
    }

    pub fn pruned(&self) -> u64 {
        self.queue.shared.counters.pruned + self.writer.shared.counters.pruned
    }

    pub fn send(&mut self, packet: &[u8]) -> Result<Vec<Packet>, TranslateError> {
        let mut queued = BytesMut::new();
        let packets = match down(&mut self.queue, packet, &mut queued, &mut self.buffers)? {
            Translated::Unchanged => vec![packet.to_vec()],
            Translated::Written => split_records(&queued),
        };
        let mut sent = Vec::new();
        for packet in packets {
            let mut records = BytesMut::new();
            match session_down(&mut self.writer, &packet, &mut records, &mut self.buffers)? {
                Translated::Unchanged => sent.push(split(&packet)),
                Translated::Written => {
                    sent.extend(split_records(&records).iter().map(|packet| split(packet)));
                }
            }
        }
        if let Some(fact) = self.queue.shared.registries.writer.take() {
            self.writer.shared.registries.writer.receive_fact(fact)?;
        }
        Ok(sent)
    }
}

fn split(packet: &[u8]) -> Packet {
    let mut body = packet;
    let id = VarInt::decode(&mut body).unwrap().0;
    (id, body.to_vec())
}

fn split_records(records: &[u8]) -> Vec<Vec<u8>> {
    record_packets(records)
        .map(|packet| packet.unwrap().to_vec())
        .collect()
}

pub fn lengthed(table: &ShapeTable<'_>, body: &[u8]) -> Vec<u8> {
    let (slot, stack) = body.split_at(2);
    let mut out = slot.to_vec();
    match add_lengths(table, stack, &mut out, &mut Budget::default()) {
        Ok(()) => out,
        Err(_) => body.to_vec(),
    }
}

pub fn unlengthed(body: &[u8]) -> Vec<u8> {
    let (slot, stack) = body.split_at(2);
    let mut out = slot.to_vec();
    strip_lengths(&SHAPES_777, stack, &mut out, &mut Budget::default()).unwrap();
    out
}
