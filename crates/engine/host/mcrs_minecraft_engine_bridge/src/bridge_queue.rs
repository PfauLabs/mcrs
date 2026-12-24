use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::component::Component;
use bytes::Bytes;
use mcrs_minecraft_engine_connection::PacketKind;
use mcrs_minecraft_protocol::frame::PacketLife;

use crate::player_chat_index::PlayerChatIndex;
use mcrs_minecraft_engine_bus::{DisconnectCause, OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_text::Text;

#[derive(Component, Default)]
pub struct OutboundQueue {
    pub(crate) packets: VecDeque<QueuedPacket>,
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

    pub fn total_len(&self) -> usize {
        self.packets.len()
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

#[derive(Clone, Debug)]
pub enum QueuedPacket {
    Payload(PacketPayload),
    Encoded(EncodedPacket),
    Records(Vec<Bytes>),
    PlayerChat(Bytes),
    Disconnect {
        cause: DisconnectCause,
        reason: Text,
    },
}

#[derive(Clone, Debug)]
pub struct EncodedPacket {
    pub kind: PacketKind,
    pub changes_prediction: bool,
    pub life: PacketLife,
    pub packet: Bytes,
}

pub(crate) fn payload_changes_prediction(payload: &PacketPayload) -> bool {
    matches!(
        payload,
        PacketPayload::BlockUpdate(_)
            | PacketPayload::SectionBlocksUpdate(_)
            | PacketPayload::ChunkLoad { .. }
            | PacketPayload::ChunkUnload(_)
            | PacketPayload::PlayerAbilities(_)
            | PacketPayload::OwnEntityState(_)
    )
}

pub(crate) fn payload_kind(payload: &PacketPayload) -> PacketKind {
    match payload {
        PacketPayload::EntityPosSync(_) => PacketKind::EntityMove,
        PacketPayload::Replication(_) => PacketKind::Replication,
        PacketPayload::PlayerInfoUpdate { .. } | PacketPayload::TabList(_) => {
            PacketKind::PlayerInfo
        }
        PacketPayload::ChunkLoad { .. }
        | PacketPayload::ChunkUnload(_)
        | PacketPayload::ChunkBatchStart(_)
        | PacketPayload::ChunkBatchFinished(_)
        | PacketPayload::LightUpdate(_) => PacketKind::Chunk,
        _ => PacketKind::Other,
    }
}

impl QueuedPacket {
    #[must_use]
    pub fn changes_prediction(&self) -> bool {
        match self {
            Self::Payload(payload) => payload_changes_prediction(payload),
            Self::Encoded(encoded) => encoded.changes_prediction,
            Self::Records(_) | Self::PlayerChat(_) | Self::Disconnect { .. } => false,
        }
    }

    pub fn kind(&self) -> PacketKind {
        match self {
            Self::Payload(payload) => payload_kind(payload),
            Self::Encoded(encoded) => encoded.kind,
            Self::Records(_) => PacketKind::Replication,
            Self::PlayerChat(_) | Self::Disconnect { .. } => PacketKind::Other,
        }
    }
}

impl From<PacketPayload> for QueuedPacket {
    fn from(payload: PacketPayload) -> Self {
        let kind = payload_kind(&payload);
        let changes_prediction = payload_changes_prediction(&payload);
        match payload {
            PacketPayload::ChunkLoad { packet, life, .. }
            | PacketPayload::Commands { packet, life } => Self::Encoded(EncodedPacket {
                kind,
                changes_prediction,
                life,
                packet,
            }),
            PacketPayload::Replication(records) => Self::Records(records),
            PacketPayload::Disconnect { cause, reason } => Self::Disconnect { cause, reason },
            payload => Self::Payload(payload),
        }
    }
}
