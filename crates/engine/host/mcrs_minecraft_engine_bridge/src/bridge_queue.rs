use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::component::Component;

use crate::held_scenery::{HeldScenery, ReleasedPart, SceneryKind, SceneryPlace};
use crate::player_chat_index::PlayerChatIndex;
use crate::queued_packet::QueuedPacket;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_protocol::frame::PacketHead;

const PACKETS_KEPT_WHILE_IDLE: usize = 4;

#[derive(Component, Default)]
pub struct OutboundQueue {
    packets: VecDeque<QueuedPacket>,
    scenery: HeldScenery,
    chat_index: PlayerChatIndex,
    write_time: Duration,
    counted: usize,
    work: usize,
    held_bytes: usize,
}

impl OutboundQueue {
    pub fn push_queued(&mut self, packet: QueuedPacket) {
        self.packets.push_back(packet);
    }

    pub(crate) fn pop_packet(&mut self) -> Option<QueuedPacket> {
        let is_packet =
            |queued: &mut QueuedPacket| !matches!(queued, QueuedPacket::Disconnect { .. });
        self.packets.pop_front_if(is_packet)
    }

    pub(crate) fn put_back(&mut self, packet: QueuedPacket) {
        self.packets.push_front(packet);
    }

    pub(crate) fn end_with_kick(&mut self) -> Option<QueuedPacket> {
        let kick = self.packets.pop_front();
        self.packets.clear();
        self.finish_write();
        kick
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
                self.packets.extend(self.scenery.take_place(place));
            }
            ReleasedPart::All if is_current => self.release_all(),
            ReleasedPart::Place(_) | ReleasedPart::All => {}
            ReleasedPart::Ping(ping) => {
                self.push_queued(QueuedPacket::Payload(PacketPayload::Ping(ping)));
            }
        }
    }

    pub(crate) fn release_all(&mut self) {
        self.packets.extend(self.scenery.take_all());
    }

    pub fn total_len(&self) -> usize {
        self.packets.iter().map(QueuedPacket::count).sum()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }

    pub(crate) fn uncounted(&self) -> impl Iterator<Item = &QueuedPacket> {
        self.packets.iter().skip(self.counted)
    }

    pub(crate) fn count_all(&mut self, work: usize) -> usize {
        self.counted = self.packets.len();
        self.work = self.work.saturating_add(work);
        self.work
    }

    pub(crate) fn held_bytes(&self) -> usize {
        self.held_bytes
    }

    pub(crate) fn hold_behind_frame(&mut self, bytes: usize) -> bool {
        let is_new = self.held_bytes == 0 || self.packets.len() < self.counted;
        self.counted = self.packets.len();
        self.held_bytes = bytes;
        is_new
    }

    pub(crate) fn finish_write(&mut self) {
        self.packets.shrink_to(PACKETS_KEPT_WHILE_IDLE);
        self.counted = 0;
        self.work = 0;
        self.held_bytes = 0;
    }

    pub(crate) fn count_write(&mut self, spent: Duration) {
        self.write_time = self.write_time.saturating_add(spent);
    }

    #[must_use]
    pub fn write_time(&self) -> Duration {
        self.write_time
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &QueuedPacket> + ExactSizeIterator {
        self.packets.iter()
    }
}
