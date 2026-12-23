use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{SHAPES_777, ShapeTable};
use mcrs_minecraft_item_stack_wire::{add_lengths, strip_lengths};
use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{PacketFrame, Translated};
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{Hop, Session, down, session_down, up};
use mcrs_minecraft_protocol_translation_core::{Counters, Schema, Settings, TranslateError};

use crate::wire_names;

pub type Packet = (i32, Vec<u8>);

pub fn var_int(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    mcrs_minecraft_protocol::Encode::encode(&VarInt(value), &mut out).unwrap();
    out
}

pub fn string(value: &str) -> Vec<u8> {
    [
        var_int(i32::try_from(value.len()).unwrap()),
        value.as_bytes().to_vec(),
    ]
    .concat()
}

pub fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    let qualified = |name: &str| {
        if name.contains(':') {
            name.to_owned()
        } else {
            format!("minecraft:{name}")
        }
    };
    let schema = Schema::of(protocol).unwrap();
    let keys = &wire_names::of(schema, "registries.json")[&qualified(registry)];
    let key = qualified(key);
    let at = keys.iter().position(|other| *other == key).unwrap();
    i32::try_from(at).unwrap()
}

pub fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    [var_int(id), body.to_vec()].concat()
}

pub fn login_body(entity: i32) -> Vec<u8> {
    [
        entity.to_be_bytes().to_vec(),
        vec![0],
        var_int(1),
        string("minecraft:overworld"),
        var_int(20),
        var_int(10),
        var_int(10),
        vec![0, 1, 0],
        var_int(0),
        string("minecraft:overworld"),
        vec![1, 0xFF],
        vec![0, 1, 0],
        var_int(0),
        var_int(63),
    ]
    .concat()
}

pub struct Driver {
    queue: Session,
    writer: Session,
    buffers: TranslationBuffers,
}

impl Driver {
    pub fn login(settings: Settings) -> Self {
        let session = || Hop::V777.session(settings).unwrap();
        Self {
            queue: session(),
            writer: session(),
            buffers: TranslationBuffers::default(),
        }
    }

    pub fn configuration(settings: Settings) -> Self {
        let mut driver = Self::login(settings);
        driver
            .send(&packet(
                clientbound_v777::login_clientbound::LOGIN_FINISHED,
                &[],
            ))
            .unwrap();
        driver
    }

    pub fn play(settings: Settings) -> Self {
        let mut driver = Self::configuration(settings);
        let finish = packet(
            clientbound_v778::configuration_clientbound::FINISH_CONFIGURATION,
            &[],
        );
        driver.send(&finish).unwrap();
        driver
    }

    pub fn player(entity: i32) -> Self {
        let mut driver = Self::play(Settings::default());
        driver
            .down(
                clientbound_v778::play_clientbound::LOGIN,
                &login_body(entity),
            )
            .unwrap();
        driver
    }

    pub fn counters(&self) -> Counters {
        let (queue, writer) = (self.queue.shared.counters, self.writer.shared.counters);
        Counters {
            translated: queue.translated + writer.translated,
            dropped: queue.dropped + writer.dropped,
            degraded: queue.degraded + writer.degraded,
            pruned: queue.pruned + writer.pruned,
            emulated: queue.emulated + writer.emulated,
            entity_cap_reached: queue.entity_cap_reached + writer.entity_cap_reached,
            resynced: queue.resynced + writer.resynced,
        }
    }

    pub fn send(&mut self, packet: &[u8]) -> Result<Vec<Packet>, TranslateError> {
        let route = Hop::V777.route();
        let mut queued = BytesMut::new();
        let packets = match down(
            route,
            &mut self.queue,
            packet,
            &mut queued,
            &mut self.buffers,
        )? {
            Translated::Unchanged => vec![packet.to_vec()],
            Translated::Written => split_records(&queued),
        };
        let mut sent = Vec::new();
        for packet in packets {
            let mut records = BytesMut::new();
            match session_down(
                route,
                &mut self.writer,
                &packet,
                &mut records,
                &mut self.buffers,
            )? {
                Translated::Unchanged => sent.push(split(&packet)),
                Translated::Written => {
                    sent.extend(split_records(&records).iter().map(|packet| split(packet)));
                }
            }
        }
        Ok(sent)
    }

    pub fn down(&mut self, id: i32, body: &[u8]) -> Result<Vec<Packet>, TranslateError> {
        self.send(&packet(id, body))
    }

    pub fn up(&mut self, id: i32, body: &[u8]) -> Result<Vec<Packet>, TranslateError> {
        let creative = id == serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT;
        let sent = if creative {
            lengthed(&SHAPES_777, body)
        } else {
            body.to_vec()
        };
        let frame = PacketFrame {
            id,
            body: Bytes::from(sent.clone()),
        };
        let mut out = Vec::new();
        let translated = up(
            Hop::V777.route(),
            &mut self.queue,
            &frame,
            &mut out,
            &mut self.buffers,
        )?;
        let restored = |id: i32, body: &[u8]| {
            if creative && id == serverbound_v778::play_serverbound::SET_CREATIVE_MODE_SLOT {
                unlengthed(body)
            } else {
                body.to_vec()
            }
        };
        match translated {
            Translated::Unchanged => Ok(vec![(id, restored(id, &sent))]),
            Translated::Written => Ok(out
                .iter()
                .map(|frame| (frame.id, restored(frame.id, &frame.body)))
                .collect()),
        }
    }
}

fn split(packet: &[u8]) -> Packet {
    let mut body = packet;
    let id = VarInt::decode(&mut body).unwrap().0;
    (id, body.to_vec())
}

fn split_records(records: &[u8]) -> Vec<Vec<u8>> {
    let mut rest = records;
    let mut packets = Vec::new();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let (packet, tail) = tail
            .split_at_checked(usize::try_from(u32::from_be_bytes(*length)).unwrap())
            .unwrap();
        packets.push(packet.to_vec());
        rest = tail;
    }
    packets
}

pub fn lengthed(table: &ShapeTable<'_>, body: &[u8]) -> Vec<u8> {
    let (slot, stack) = body.split_at(2);
    let mut out = slot.to_vec();
    match add_lengths(table, stack, &mut out) {
        Ok(()) => out,
        Err(_) => body.to_vec(),
    }
}

pub fn unlengthed(body: &[u8]) -> Vec<u8> {
    let (slot, stack) = body.split_at(2);
    let mut out = slot.to_vec();
    strip_lengths(&SHAPES, stack, &mut out).unwrap();
    out
}
