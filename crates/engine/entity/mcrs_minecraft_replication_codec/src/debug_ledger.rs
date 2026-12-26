use std::collections::BTreeMap;
use std::mem;

use bytes::Bytes;
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_debug_value::{DebugChange, DebugType, DebugUpdate, DebugValue};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundDebugEntityValue;
use mcrs_minecraft_replication::{DebugReceiver, record, wire_id};

use crate::delivery::Delivery;
use crate::hold_set::HoldSet;
use crate::mob_trackers::MobTrackers;

const COUNTDOWN_STEP: i32 = 10;

#[derive(Debug, Default)]
pub(crate) struct DebugLedger {
    current: BTreeMap<Topic, Current>,
    changed: BTreeMap<Topic, Option<DebugValue>>,
    revision: u64,
    receivers: BTreeMap<ViewerId, DebugReceiver>,
    held: BTreeMap<ViewerId, BTreeMap<Topic, Held>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Topic {
    subject: EntityId,
    kind: DebugType,
}

#[derive(Debug)]
struct Current {
    value: DebugValue,
    revision: u64,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    revision: u64,
    countdown: Option<VarInt>,
}

impl Current {
    fn held(&self) -> Held {
        let countdown = match &self.value {
            DebugValue::Path(path) => Some(path.countdown),
            DebugValue::Goals(_) => None,
        };
        Held {
            revision: self.revision,
            countdown,
        }
    }
}

impl Held {
    fn is_stale(self, now: Self) -> bool {
        self.revision != now.revision
            || match (self.countdown, now.countdown) {
                (Some(VarInt(held)), Some(VarInt(now))) => {
                    now > held || now < held && now % COUNTDOWN_STEP == 0
                }
                _ => false,
            }
    }
}

impl DebugLedger {
    pub(crate) fn record(&mut self, subject: EntityId, change: &DebugChange) {
        match change {
            DebugChange::Update(update) => {
                let topic = Topic {
                    subject,
                    kind: update.kind(),
                };
                let value = match update {
                    DebugUpdate::Set(value) => Some(value.clone()),
                    DebugUpdate::Clear(_) => None,
                };
                self.changed.insert(topic, value);
            }
            DebugChange::Countdown(countdown) => {
                let topic = Topic {
                    subject,
                    kind: DebugType::EntityPaths,
                };
                let value = match self.changed.get_mut(&topic) {
                    Some(changed) => changed.as_mut(),
                    None => self
                        .current
                        .get_mut(&topic)
                        .map(|current| &mut current.value),
                };
                if let Some(DebugValue::Path(path)) = value {
                    path.countdown = *countdown;
                }
            }
        }
    }

    pub(crate) fn remove_subject(&mut self, subject: EntityId) {
        self.current.retain(|topic, _| topic.subject != subject);
        self.changed.retain(|topic, _| topic.subject != subject);
    }

    pub(crate) fn set_receiver(&mut self, viewer: ViewerId, receiver: DebugReceiver) {
        if receiver.types.is_empty() {
            self.remove_viewer(viewer);
            return;
        }
        self.receivers.insert(viewer, receiver);
        if let Some(held) = self.held.get_mut(&viewer) {
            held.retain(|topic, _| receiver.types.contains(topic.kind));
        }
    }

    pub(crate) fn remove_viewer(&mut self, viewer: ViewerId) {
        self.receivers.remove(&viewer);
        self.held.remove(&viewer);
    }

    pub(crate) fn lose(&mut self, viewer: ViewerId, subject: EntityId) {
        if let Some(held) = self.held.get_mut(&viewer) {
            held.retain(|topic, _| topic.subject != subject);
        }
    }

    pub(crate) fn forget(&mut self, viewer: ViewerId) {
        self.held.remove(&viewer);
    }

    pub(crate) fn finish_tick(
        &mut self,
        holds: &HoldSet,
        mobs: &MobTrackers,
        delivery: &mut Delivery,
    ) {
        self.settle();
        if self.receivers.is_empty() {
            return;
        }
        self.send_values(holds, mobs, delivery);
        self.send_clears(mobs, delivery);
    }

    fn settle(&mut self) {
        for (topic, value) in mem::take(&mut self.changed) {
            let Some(value) = value else {
                self.current.remove(&topic);
                continue;
            };
            match self.current.get_mut(&topic) {
                Some(current) if is_same_but_countdown(&current.value, &value) => {
                    current.value = value;
                }
                _ => {
                    self.revision = self.revision.wrapping_add(1);
                    let revision = self.revision;
                    self.current.insert(topic, Current { value, revision });
                }
            }
        }
    }

    fn send_values(&mut self, holds: &HoldSet, mobs: &MobTrackers, delivery: &mut Delivery) {
        for (&topic, current) in &self.current {
            let now = current.held();
            let mut packet = None;
            for &viewer in holds.holders(topic.subject) {
                let receives = self
                    .receivers
                    .get(&viewer)
                    .is_some_and(|receiver| receiver.receives(topic.kind));
                if !receives || mobs.is_behind(viewer) {
                    continue;
                }
                let held = self.held.entry(viewer).or_default();
                if held.get(&topic).is_some_and(|held| !held.is_stale(now)) {
                    continue;
                }
                if packet.is_none() {
                    packet = encode(topic, DebugUpdate::Set(current.value.clone()));
                }
                let Some(packet) = &packet else {
                    break;
                };
                delivery.owe(viewer, packet.clone());
                held.insert(topic, now);
            }
        }
    }

    fn send_clears(&mut self, mobs: &MobTrackers, delivery: &mut Delivery) {
        for (&viewer, held) in &mut self.held {
            if mobs.is_behind(viewer) {
                continue;
            }
            let receiver = self.receivers.get(&viewer);
            held.retain(|&topic, _| {
                let is_kept = self.current.contains_key(&topic)
                    && receiver.is_some_and(|receiver| receiver.receives(topic.kind));
                if !is_kept && let Some(packet) = encode(topic, DebugUpdate::Clear(topic.kind)) {
                    delivery.owe(viewer, packet);
                }
                is_kept
            });
        }
    }
}

fn is_same_but_countdown(left: &DebugValue, right: &DebugValue) -> bool {
    match (left, right) {
        (DebugValue::Path(left), DebugValue::Path(right)) => left.route == right.route,
        _ => left == right,
    }
}

fn encode(topic: Topic, update: DebugUpdate) -> Option<Bytes> {
    let packet = ClientboundDebugEntityValue {
        entity_id: wire_id(topic.subject),
        update,
    };
    record(&packet)
        .inspect_err(|error| tracing::warn!("a debug value did not encode: {error:#}"))
        .ok()
}
