use std::collections::BTreeMap;
use std::sync::LazyLock;

use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound::SYSTEM_CHAT;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::play_serverbound::SET_CREATIVE_MODE_SLOT;
use mcrs_minecraft_protocol_translation_769::{HOP, State};
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx, json_to_text};
use serde_json::Value;

pub const NEWER: i32 = 770;
pub const OLDER: i32 = 769;

type Registries = BTreeMap<String, Vec<String>>;

fn registries(protocol: i32) -> Registries {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/registries.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

pub fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    static NEWER_KEYS: LazyLock<Registries> = LazyLock::new(|| registries(NEWER));
    static OLDER_KEYS: LazyLock<Registries> = LazyLock::new(|| registries(OLDER));
    let keys = if protocol == NEWER {
        &NEWER_KEYS
    } else {
        &OLDER_KEYS
    };
    let key = format!("minecraft:{key}");
    let at = keys[&format!("minecraft:{registry}")]
        .iter()
        .position(|other| *other == key);
    i32::try_from(at.unwrap()).unwrap()
}

pub fn encoded(value: impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

pub fn var(value: i32) -> Vec<u8> {
    encoded(VarInt(value))
}

pub fn item(protocol: i32, key: &str) -> Vec<u8> {
    var(id(protocol, "item", key))
}

pub fn component(protocol: i32, key: &str) -> Vec<u8> {
    var(id(protocol, "data_component_type", key))
}

pub fn holder(protocol: i32, sound: &str) -> Vec<u8> {
    var(id(protocol, "sound_event", sound) + 1)
}

pub struct Run {
    pub hop: HopContext,
    pub session: SessionState,
    pub state: State,
}

impl Run {
    pub fn new() -> Self {
        let (newer, older) = (Schema::of(NEWER).unwrap(), Schema::of(OLDER).unwrap());
        Self {
            hop: HopContext::new(newer, older).unwrap(),
            session: SessionState::new(Settings::default(), newer, older).unwrap(),
            state: State::default(),
        }
    }

    pub fn send(&mut self, up: bool, packet: i32, body: &[u8]) -> Vec<u8> {
        self.send_in(Phase::Game, up, packet, body)
    }

    pub fn send_in(&mut self, phase: Phase, up: bool, packet: i32, body: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut ctx = Ctx::new(
            &self.hop,
            &mut self.session,
            &mut self.state,
            Records { buf: &mut buf },
        );
        let frame = Frame { id: packet, body };
        let translated = if up {
            rules::up(&HOP, &mut ctx, phase, frame)
        } else {
            rules::down(&HOP, &mut ctx, phase, frame)
        }
        .unwrap();
        if translated == Translated::Unchanged {
            return body.to_vec();
        }
        let mut record = &buf[4..];
        VarInt::decode(&mut record).unwrap();
        record.to_vec()
    }
}

pub type Values = Vec<(&'static str, Vec<u8>)>;

pub fn stack(protocol: i32, key: &str, values: &Values, removals: &[&str]) -> Vec<u8> {
    let count = |len: usize| var(i32::try_from(len).unwrap());
    let mut body = [
        var(1),
        item(protocol, key),
        count(values.len()),
        count(removals.len()),
    ]
    .concat();
    for (key, value) in values {
        body.extend(component(protocol, key));
        body.extend(value);
    }
    body.extend(removals.iter().flat_map(|key| component(protocol, key)));
    body
}

pub fn creative(protocol: i32, key: &str, values: &Values) -> Vec<u8> {
    if protocol == OLDER {
        return [vec![0, 36], stack(protocol, key, values, &[])].concat();
    }
    let count = var(i32::try_from(values.len()).unwrap());
    let mut body = [vec![0, 36], var(1), item(protocol, key), count, var(0)].concat();
    for (key, value) in values {
        body.extend(component(protocol, key));
        body.extend(var(i32::try_from(value.len()).unwrap()));
        body.extend(value);
    }
    body
}

pub fn tag(json: &Value) -> NbtTag {
    json_to_text(&json.to_string()).unwrap()
}

pub fn sorted(mut tag: NbtTag) -> NbtTag {
    match &mut tag {
        NbtTag::Compound(compound) => {
            for (_, child) in &mut compound.child_tags {
                *child = sorted(child.clone());
            }
            compound.child_tags.sort_by(|a, b| a.0.cmp(&b.0));
        }
        NbtTag::List(list) => {
            for child in list {
                *child = sorted(child.clone());
            }
        }
        _ => {}
    }
    tag
}

pub fn chat(run: &mut Run, text: &Value) -> NbtTag {
    let body = [encoded(tag(text)), vec![0]].concat();
    let sent = run.send(false, SYSTEM_CHAT, &body);
    let mut rest = sent.as_slice();
    let text = NbtTag::decode(&mut rest).unwrap();
    assert_eq!(rest, [0]);
    sorted(text)
}

pub fn creative_value(run: &mut Run, component: &'static str, value: Vec<u8>) -> Vec<u8> {
    let sent = run.send(
        true,
        SET_CREATIVE_MODE_SLOT,
        &creative(OLDER, "stick", &vec![(component, value)]),
    );
    let head = creative(NEWER, "stick", &vec![(component, Vec::new())]);
    let mut rest = sent.strip_prefix(&head[..head.len() - 1]).unwrap();
    let len = VarInt::decode(&mut rest).unwrap().0;
    assert_eq!(usize::try_from(len).unwrap(), rest.len());
    rest.to_vec()
}
