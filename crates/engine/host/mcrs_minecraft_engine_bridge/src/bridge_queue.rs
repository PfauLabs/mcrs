use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::component::Component;

use crate::held_scenery::{HeldScenery, ReleasedPart, SceneryKind, SceneryPlace};
use crate::player_chat_index::PlayerChatIndex;
use crate::queued_packet::QueuedPacket;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_network::PacketKey;
use mcrs_minecraft_protocol::frame::PacketHead;

const PACKETS_KEPT_WHILE_IDLE: usize = 4;

#[derive(Component, Default)]
pub struct OutboundQueue {
    packets: VecDeque<QueueEntry>,
    scenery: HeldScenery,
    chat_index: PlayerChatIndex,
    write_time: Duration,
    planned: usize,
    work: usize,
    planned_bytes: usize,
}

pub(crate) struct QueueEntry {
    pub(crate) packet: QueuedPacket,
    pub(crate) cost: PacketCost,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct PacketCost {
    pub(crate) work: u32,
    pub(crate) bytes: u32,
}

impl PacketCost {
    pub(crate) fn new(work: usize, bytes: usize) -> Self {
        Self {
            work: u32::try_from(work).unwrap_or(u32::MAX),
            bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
        }
    }
}

impl From<QueuedPacket> for QueueEntry {
    fn from(packet: QueuedPacket) -> Self {
        Self {
            packet,
            cost: PacketCost::default(),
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
        self.work = self.work.saturating_sub(entry.cost.work as usize);
        self.planned_bytes = self.planned_bytes.saturating_sub(entry.cost.bytes as usize);
        self.planned = self.planned.saturating_sub(1);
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
        self.planned_bytes = 0;
        self.finish_write();
        kick.map(|entry| entry.packet)
    }

    pub(crate) fn chat_head(&self) -> PacketHead {
        self.chat_index.head()
    }

    pub(crate) fn advance_chat(&mut self) {
        self.chat_index.advance();
    }

    pub(crate) fn start_play(&mut self) {
        self.chat_index.start_play();
    }

    pub(crate) fn place_of(&mut self, kind: SceneryKind) -> Option<SceneryPlace> {
        self.scenery.place_of(kind)
    }

    pub(crate) fn hold_scenery(&mut self, place: SceneryPlace, packet: QueuedPacket) {
        self.scenery.hold(place, packet);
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

    pub(crate) fn plan(&mut self, mut cost_of: impl FnMut(&QueuedPacket) -> PacketCost) {
        let last = self.planned.checked_sub(1);
        let last = last.and_then(|last| self.packets.get(last));
        if last.is_some_and(|last| last.packet.is_barrier()) {
            return;
        }
        for entry in self.packets.iter_mut().skip(self.planned) {
            entry.cost = cost_of(&entry.packet);
            self.work = self.work.saturating_add(entry.cost.work as usize);
            self.planned_bytes = self.planned_bytes.saturating_add(entry.cost.bytes as usize);
            self.planned = self.planned.saturating_add(1);
            if entry.packet.is_barrier() {
                break;
            }
        }
    }

    pub(crate) fn work(&self) -> usize {
        self.work
    }

    pub(crate) fn held_bytes(&self, bytes_of: impl Fn(&QueuedPacket) -> usize) -> usize {
        if self.planned == 0 {
            return 0;
        }
        let entries = self.packets.len().saturating_mul(size_of::<QueueEntry>());
        let unplanned = self.iter().skip(self.planned).map(bytes_of);
        unplanned.fold(
            entries.saturating_add(self.planned_bytes),
            usize::saturating_add,
        )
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
