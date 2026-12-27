use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::component::Component;

use crate::held_scenery::{HeldScenery, ReleasedPart, SceneryKind, SceneryPlace};
use crate::player_chat_index::PlayerChatIndex;
use crate::queued_packet::QueuedPacket;
use mcrs_minecraft_engine_bus::{BatchNumber, PacketPayload};
use mcrs_minecraft_network::PacketKey;
use mcrs_minecraft_protocol::frame::PacketHead;

const PACKETS_KEPT_WHILE_IDLE: usize = 4;

#[derive(Component, Default)]
pub struct OutboundQueue {
    packets: VecDeque<QueueEntry>,
    scenery: HeldScenery,
    chat_index: PlayerChatIndex,
    write_time: Duration,
    counted: usize,
    work: usize,
    held: usize,
    held_bytes: usize,
    held_batches: VecDeque<BatchNumber>,
}

struct QueueEntry {
    packet: QueuedPacket,
    work: u32,
    held_bytes: u32,
}

impl From<QueuedPacket> for QueueEntry {
    fn from(packet: QueuedPacket) -> Self {
        Self {
            packet,
            work: 0,
            held_bytes: 0,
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

    pub(crate) fn pop_packet(&mut self) -> Option<QueuedPacket> {
        self.next_packet()?;
        let QueueEntry {
            packet,
            work,
            held_bytes,
        } = self.packets.pop_front()?;
        self.work = self.work.saturating_sub(work as usize);
        self.held_bytes = self.held_bytes.saturating_sub(held_bytes as usize);
        if self.held > 0 && matches!(packet, QueuedPacket::Crowd(_)) {
            self.held_batches.pop_front();
        }
        self.counted = self.counted.saturating_sub(1);
        self.held = self.held.saturating_sub(1);
        Some(packet)
    }

    pub(crate) fn waits_for(&self) -> Option<PacketKey> {
        self.next_packet()?.source().map(PacketKey::of)
    }

    pub(crate) fn end_with_kick(&mut self) -> Option<QueuedPacket> {
        let kick = self.packets.pop_front();
        self.packets.clear();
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

    pub(crate) fn has_uncounted(&self) -> bool {
        self.packets.len() > self.counted
    }

    pub(crate) fn count_new(&mut self, work_of: impl FnMut(&QueuedPacket) -> Option<usize>) {
        let packets = self.packets.iter_mut().skip(self.counted);
        let works = packets.scan(work_of, |work_of, entry| {
            let work = work_of(&entry.packet)?;
            entry.work = u32::try_from(work).unwrap_or(u32::MAX);
            Some(entry.work as usize)
        });
        self.work = works.fold(self.work, usize::saturating_add);
        self.counted = self.packets.len();
    }

    pub(crate) fn work(&self) -> usize {
        self.work
    }

    pub(crate) fn held_bytes(&self) -> usize {
        self.held_bytes
    }

    pub(crate) fn held_batches(&self) -> impl Iterator<Item = BatchNumber> {
        self.held_batches.iter().copied()
    }

    pub(crate) fn hold_behind_frame(&mut self, bytes_of: impl Fn(&QueuedPacket) -> usize) {
        for entry in self.packets.iter_mut().skip(self.held) {
            let bytes = size_of::<QueueEntry>().saturating_add(bytes_of(&entry.packet));
            entry.held_bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
            self.held_bytes = self.held_bytes.saturating_add(entry.held_bytes as usize);
            if let QueuedPacket::Crowd(picks) = &entry.packet {
                self.held_batches.push_back(picks.batch);
            }
        }
        self.held = self.packets.len();
    }

    pub(crate) fn finish_write(&mut self) {
        self.packets.shrink_to(PACKETS_KEPT_WHILE_IDLE);
        self.counted = 0;
        self.work = 0;
        self.held = 0;
        self.held_bytes = 0;
        self.held_batches = VecDeque::new();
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
