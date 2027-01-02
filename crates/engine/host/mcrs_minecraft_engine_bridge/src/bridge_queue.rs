use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::component::Component;

use crate::held_scenery::{HeldScenery, ReleasedPart, SceneryKind, SceneryPlace};
use crate::queued_packet::QueuedPacket;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_network::PacketKey;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::frame::PacketHead;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerChat;
use mcrs_minecraft_wire::VarInt;

const PACKETS_KEPT_WHILE_IDLE: usize = 4;

#[derive(Component, Default)]
pub struct OutboundQueue {
    packets: VecDeque<QueueEntry>,
    scenery: HeldScenery,
    chat_index: i32,
    write_time: Duration,
    planned: usize,
    work: usize,
    measured: usize,
    bytes: usize,
}

pub(crate) struct QueueEntry {
    pub(crate) packet: QueuedPacket,
    pub(crate) work: u32,
    pub(crate) bytes: u32,
}

impl From<QueuedPacket> for QueueEntry {
    fn from(packet: QueuedPacket) -> Self {
        Self {
            packet,
            work: 0,
            bytes: 0,
        }
    }
}

impl OutboundQueue {
    pub fn push_queued(&mut self, packet: QueuedPacket) {
        self.packets.push_back(packet.into());
    }

    pub(crate) fn next_packet(&self) -> Option<&QueuedPacket> {
        let packet = &self.packets.front()?.packet;
        (!matches!(packet, QueuedPacket::Disconnect { .. })).then_some(packet)
    }

    pub(crate) fn next_planned(&self) -> Option<&QueuedPacket> {
        self.next_packet().filter(|_| self.planned > 0)
    }

    pub(crate) fn pop_packet(&mut self) -> Option<QueueEntry> {
        self.next_packet()?;
        let entry = self.packets.pop_front()?;
        self.work = self.work.saturating_sub(entry.work as usize);
        self.bytes = self.bytes.saturating_sub(entry.bytes as usize);
        self.planned = self.planned.saturating_sub(1);
        self.measured = self.measured.saturating_sub(1);
        Some(entry)
    }

    pub(crate) fn waits_for(&self) -> Option<PacketKey> {
        self.next_planned()?.source().map(PacketKey::of)
    }

    pub(crate) fn end_with_kick(&mut self) -> Option<QueuedPacket> {
        let kick = self.packets.pop_front();
        self.packets.clear();
        self.planned = 0;
        self.work = 0;
        self.measured = 0;
        self.bytes = 0;
        self.finish_write();
        kick.map(|entry| entry.packet)
    }

    pub(crate) fn chat_head(&self) -> PacketHead {
        PacketHead::new(ClientboundPlayerChat::ID, VarInt(self.chat_index))
    }

    pub(crate) fn advance_chat(&mut self) {
        self.chat_index = self.chat_index.wrapping_add(1);
    }

    pub(crate) fn start_play(&mut self) {
        self.chat_index = 0;
    }

    pub(crate) fn place_of(&mut self, kind: SceneryKind) -> Option<SceneryPlace> {
        self.scenery.place_of(kind)
    }

    pub(crate) fn hold_scenery(&mut self, place: SceneryPlace, packet: QueuedPacket, bytes: usize) {
        self.scenery.hold(place, packet, bytes);
    }

    pub(crate) fn is_scenery_full(&self) -> bool {
        self.scenery.is_full()
    }

    pub(crate) fn begin_join(&mut self) -> u32 {
        self.release_all();
        self.scenery.begin()
    }

    pub(crate) fn release(&mut self, join: u32, part: ReleasedPart) {
        let is_current = self.scenery.is_join(join);
        match part {
            ReleasedPart::Place(place) if is_current => {
                let packets = self.scenery.take_place(place);
                self.packets
                    .extend(packets.into_iter().map(QueueEntry::from));
            }
            ReleasedPart::All if is_current => self.release_all(),
            ReleasedPart::Place(_) | ReleasedPart::All => {}
            ReleasedPart::Ping(ping) => {
                self.push_queued(QueuedPacket::Payload(PacketPayload::Ping(ping)));
            }
        }
    }

    pub(crate) fn release_all(&mut self) {
        let packets = self.scenery.take_all();
        self.packets.extend(packets.map(QueueEntry::from));
    }

    pub fn total_len(&self) -> usize {
        self.iter().map(QueuedPacket::count).sum()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }

    pub(crate) fn has_unplanned(&self) -> bool {
        self.packets.len() > self.planned
    }

    pub(crate) fn plan(&mut self, mut work_of: impl FnMut(&QueuedPacket) -> usize) {
        let last = self.planned.checked_sub(1);
        let last = last.and_then(|last| self.packets.get(last));
        if last.is_some_and(|last| last.packet.is_barrier()) {
            return;
        }
        for entry in self.packets.iter_mut().skip(self.planned) {
            entry.work = u32::try_from(work_of(&entry.packet)).unwrap_or(u32::MAX);
            self.work = self.work.saturating_add(entry.work as usize);
            self.planned = self.planned.saturating_add(1);
            if entry.packet.is_barrier() {
                break;
            }
        }
    }

    pub(crate) fn work(&self) -> usize {
        self.work
    }

    pub(crate) fn measure(&mut self, bytes_of: impl Fn(&QueuedPacket) -> usize) {
        for entry in self.packets.iter_mut().skip(self.measured) {
            entry.bytes = u32::try_from(bytes_of(&entry.packet)).unwrap_or(u32::MAX);
            self.bytes = self.bytes.saturating_add(entry.bytes as usize);
        }
        self.measured = self.packets.len();
    }

    pub(crate) fn held_bytes(&self) -> usize {
        if self.planned == 0 {
            return 0;
        }
        let entries = self.packets.len().saturating_mul(size_of::<QueueEntry>());
        entries.saturating_add(self.bytes)
    }

    pub(crate) fn finish_write(&mut self) {
        self.packets.shrink_to(PACKETS_KEPT_WHILE_IDLE);
    }

    pub(crate) fn count_write(&mut self, spent: Duration) {
        self.write_time = self.write_time.saturating_add(spent);
    }

    #[must_use]
    pub fn write_time(&self) -> Duration {
        self.write_time
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &QueuedPacket> + ExactSizeIterator {
        self.packets.iter().map(|entry| &entry.packet)
    }
}
