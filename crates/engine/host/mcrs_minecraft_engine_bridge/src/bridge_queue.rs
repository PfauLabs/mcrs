use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::component::Component;

use crate::held_scenery::{HeldScenery, ReleasedPart};
use crate::player_chat_index::PlayerChatIndex;
use crate::queued_packet::QueuedPacket;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};

#[derive(Component, Default)]
pub struct OutboundQueue {
    pub(crate) packets: VecDeque<QueuedPacket>,
    pub(crate) scenery: HeldScenery,
    pub(crate) chat_index: PlayerChatIndex,
    write_time: Duration,
}

impl OutboundQueue {
    pub fn push(&mut self, pkt: OutboundPlayerPacket) {
        self.push_queued(QueuedPacket::from(pkt.data));
    }

    pub fn push_queued(&mut self, packet: QueuedPacket) {
        self.packets.push_back(packet);
    }

    pub(crate) fn release(&mut self, join: u32, part: ReleasedPart) {
        let is_current = self.scenery.is_join(join);
        match part {
            ReleasedPart::Column(column) if is_current => {
                self.packets.extend(self.scenery.take_column(column));
            }
            ReleasedPart::All if is_current => self.release_all(),
            ReleasedPart::Column(_) | ReleasedPart::All => {}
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
