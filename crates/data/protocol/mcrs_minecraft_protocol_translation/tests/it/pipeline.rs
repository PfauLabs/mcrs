use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{Encode, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{HopRules, Session, down, session_down};
use mcrs_minecraft_protocol_translation_core::put_raw;

use crate::capture::{records_of, split};

pub const PLAYER: i32 = 7;
pub const ZOMBIE: i32 = 3;

pub type Packet = (i32, Vec<u8>);

pub fn var_int(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

pub fn registry_id(protocol: i32, registry: &str, key: &str) -> i32 {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/registries.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let registries: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let at = registries[registry].iter().position(|other| other == key);
    i32::try_from(at.unwrap()).unwrap()
}

pub fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    [var_int(id), body.to_vec()].concat()
}

fn login_body(entity: i32) -> Vec<u8> {
    let overworld = [var_int(19), b"minecraft:overworld".to_vec()].concat();
    [
        entity.to_be_bytes().to_vec(),
        vec![0],
        var_int(1),
        overworld.clone(),
        var_int(20),
        var_int(10),
        var_int(10),
        vec![0, 1, 0],
        var_int(0),
        overworld,
        vec![0; 8],
        vec![1, 0xFF],
        vec![0, 1, 0],
        var_int(0),
        var_int(63),
        vec![0],
    ]
    .concat()
}

pub fn spawn(entity: i32, kind: EntityType) -> Vec<u8> {
    [
        var_int(entity),
        vec![0; 16],
        var_int(kind as i32),
        vec![0; 24],
        vec![0],
        vec![0; 3],
        var_int(0),
    ]
    .concat()
}

pub struct Pipeline<'a> {
    route: &'a [HopRules],
    queue: Session,
    writer: Session,
    pub buffers: TranslationBuffers,
    queued: BytesMut,
    sent: BytesMut,
}

impl<'a> Pipeline<'a> {
    pub fn play(route: &'a [HopRules], state: Session) -> Self {
        Self::configured(route, state, &[])
    }

    pub fn configured(route: &'a [HopRules], state: Session, configuration: &[Vec<u8>]) -> Self {
        let mut pipeline = Self {
            route,
            queue: state.clone(),
            writer: state,
            buffers: TranslationBuffers::default(),
            queued: BytesMut::new(),
            sent: BytesMut::new(),
        };
        let profile = [vec![0; 16], var_int(1), b"p".to_vec(), var_int(0)].concat();
        pipeline.pump(&packet(
            clientbound_v778::login_clientbound::LOGIN_FINISHED,
            &profile,
        ));
        for packet in configuration {
            pipeline.pump(packet);
        }
        pipeline.pump(&packet(
            clientbound_v778::configuration_clientbound::FINISH_CONFIGURATION,
            &[],
        ));
        pipeline.pump(&packet(
            clientbound_v778::play_clientbound::LOGIN,
            &login_body(PLAYER),
        ));
        pipeline.pump(&packet(
            clientbound_v778::play_clientbound::ADD_ENTITY,
            &spawn(ZOMBIE, EntityType::Zombie),
        ));
        pipeline
    }

    pub fn pump(&mut self, packet: &[u8]) {
        let Self {
            route,
            queue,
            writer,
            buffers,
            queued,
            sent,
        } = self;
        queued.clear();
        sent.clear();
        match down(route, queue, packet, queued, buffers).unwrap() {
            Translated::Unchanged => stage_two(route, writer, packet, sent, buffers),
            Translated::Written => {
                for packet in record_packets(queued) {
                    stage_two(route, writer, packet.unwrap(), sent, buffers);
                }
            }
        }
    }

    pub fn queued(&self) -> Vec<Packet> {
        packets(&self.queued)
    }

    pub fn sent(&self) -> Vec<Packet> {
        packets(&self.sent)
    }

    pub fn dropped(&self) -> u64 {
        self.queue.shared.counters.dropped
    }
}

fn stage_two(
    route: &[HopRules],
    writer: &mut Session,
    packet: &[u8],
    sent: &mut BytesMut,
    buffers: &mut TranslationBuffers,
) {
    if session_down(route, writer, packet, sent, buffers).unwrap() == Translated::Unchanged {
        put_raw(sent, packet).unwrap();
    }
}

fn packets(records: &[u8]) -> Vec<Packet> {
    records_of(records)
        .into_iter()
        .map(split)
        .map(|(id, body)| (id, body.to_vec()))
        .collect()
}
