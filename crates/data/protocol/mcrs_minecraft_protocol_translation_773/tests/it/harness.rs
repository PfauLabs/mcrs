use std::collections::BTreeMap;

use mcrs_minecraft_item_shape::{SHAPES_773, SHAPES_774, ShapeTable};
use mcrs_minecraft_item_stack_wire::{add_lengths, strip_lengths};

use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_translation_773::{HOP, State};
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Domain, Frame, HopContext, Phase, Records, Registry, Remap, Schema, SessionState,
    Settings, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx};

pub type Packets = Vec<(i32, Vec<u8>)>;

pub struct Session {
    pub hop: HopContext,
    pub state: SessionState,
    pub hop_state: State,
    edits: Edits,
    rebuilt: Vec<u8>,
}

fn schema(protocol: i32) -> Schema {
    Schema::of(protocol).unwrap()
}

impl Session {
    pub fn new() -> Self {
        Self {
            hop: HopContext::new(schema(774), schema(773)).unwrap(),
            state: SessionState::new(Settings::default(), schema(774), schema(773)).unwrap(),
            hop_state: State::default(),
            edits: Edits::default(),
            rebuilt: Vec::new(),
        }
    }

    pub fn translate_down(
        &mut self,
        phase: Phase,
        frame: Frame<'_>,
        buf: &mut Vec<u8>,
    ) -> Result<Translated, TranslateError> {
        rules::down(
            &HOP,
            &mut Ctx::new(
                &self.hop,
                &mut self.state,
                &mut self.hop_state,
                Records {
                    buf,
                    edits: &mut self.edits,
                },
                &mut self.rebuilt,
            ),
            phase,
            frame,
        )
    }

    pub fn translate_up(
        &mut self,
        phase: Phase,
        frame: Frame<'_>,
        buf: &mut Vec<u8>,
    ) -> Result<Translated, TranslateError> {
        rules::up(
            &HOP,
            &mut Ctx::new(
                &self.hop,
                &mut self.state,
                &mut self.hop_state,
                Records {
                    buf,
                    edits: &mut self.edits,
                },
                &mut self.rebuilt,
            ),
            phase,
            frame,
        )
    }

    pub fn down(&mut self, phase: Phase, id: i32, body: &[u8]) -> Packets {
        let mut buf = Vec::new();
        let translated = self
            .translate_down(phase, Frame { id, body }, &mut buf)
            .unwrap();
        self.packets(translated, phase, id, body, &buf, true)
    }

    pub fn up(&mut self, phase: Phase, id: i32, body: &[u8]) -> Packets {
        let creative = phase == Phase::Game
            && id == mcrs_minecraft_protocol_serverbound::packet_ids::v773::play_serverbound::SET_CREATIVE_MODE_SLOT;
        let sent = if creative {
            lengthed(&SHAPES_773, body)
        } else {
            body.to_vec()
        };
        let mut buf = Vec::new();
        let translated = self
            .translate_up(phase, Frame { id, body: &sent }, &mut buf)
            .unwrap();
        let packets = self.packets(translated, phase, id, &sent, &buf, false);
        if !creative {
            return packets;
        }
        packets
            .into_iter()
            .map(|(id, body)| (id, unlengthed(&body)))
            .collect()
    }

    fn packets(
        &self,
        translated: Translated,
        phase: Phase,
        id: i32,
        body: &[u8],
        buf: &[u8],
        clientbound: bool,
    ) -> Packets {
        if translated == Translated::Unchanged {
            let plan = if clientbound {
                self.hop.plans.down(phase)
            } else {
                self.hop.plans.up(phase)
            };
            return vec![(plan.unwrap().renumber(id).unwrap(), body.to_vec())];
        }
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

    pub fn counters(&self) -> Counters {
        self.state.counters
    }

    pub fn native_entity(&self, key: &str) -> u32 {
        let registry = Registry::named("minecraft:entity_type").unwrap();
        let native =
            Remap::new(self.hop.newer, Schema::native(), Domain::Registry(registry)).unwrap();
        let newer = u32::try_from(id(774, "minecraft:entity_type", key)).unwrap();
        native.get(newer).unwrap()
    }
}

pub fn split(packet: &[u8]) -> (i32, Vec<u8>) {
    let mut input = packet;
    let id = VarInt::decode(&mut input).unwrap().0;
    (id, input.to_vec())
}

pub fn keys(protocol: i32, registry: &str) -> Vec<String> {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/registries.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let mut registries: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    registries.remove(registry).unwrap()
}

pub fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    let at = keys(protocol, registry)
        .iter()
        .position(|other| other == key);
    i32::try_from(at.unwrap()).unwrap()
}

pub fn var_int(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

pub fn encoded(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

pub fn counted(dropped: u64, degraded: u64) -> Counters {
    Counters {
        dropped,
        degraded,
        ..Counters::default()
    }
}

fn lengthed(table: &ShapeTable<'_>, body: &[u8]) -> Vec<u8> {
    let (slot, stack) = body.split_at(2);
    let mut out = slot.to_vec();
    match add_lengths(table, stack, &mut out) {
        Ok(()) => out,
        Err(_) => body.to_vec(),
    }
}

fn unlengthed(body: &[u8]) -> Vec<u8> {
    let (slot, stack) = body.split_at(2);
    let mut out = slot.to_vec();
    strip_lengths(&SHAPES_774, stack, &mut out).unwrap();
    out
}
