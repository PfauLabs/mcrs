use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::component::Component;
use bytes::Bytes;
use mcrs_minecraft_engine_connection::PacketKind;
use mcrs_minecraft_protocol::frame::{PacketLife, Subjects};

use crate::held_scenery::HeldScenery;
use crate::player_chat_index::PlayerChatIndex;
use mcrs_minecraft_engine_bus::{CrowdPicks, DisconnectCause, OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_text::Text;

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

#[derive(Clone, Debug)]
pub enum QueuedPacket {
    Payload(PacketPayload),
    Encoded(EncodedPacket),
    Run(PacketRun),
    Records(Vec<Bytes>),
    Crowd(CrowdPicks),
    PlayerChat(Bytes),
    Disconnect {
        cause: DisconnectCause,
        reason: Text,
    },
}

#[derive(Clone, Debug)]
pub struct EncodedPacket {
    pub kind: PacketKind,
    pub life: PacketLife,
    pub packet: Bytes,
}

#[derive(Clone, Debug)]
pub struct PacketRun {
    pub kind: PacketKind,
    pub count: u32,
    pub subjects: Subjects,
    pub life: PacketLife,
    pub records: Bytes,
}

pub(crate) fn payload_kind(payload: &PacketPayload) -> PacketKind {
    match payload {
        PacketPayload::EntityPosSync(_) => PacketKind::EntityMove,
        PacketPayload::Replication(_) | PacketPayload::Crowd(_) => PacketKind::Replication,
        PacketPayload::PlayerInfo(_) | PacketPayload::TabList(_) => PacketKind::PlayerInfo,
        PacketPayload::ChunkLoad { .. }
        | PacketPayload::ChunkUnload(_)
        | PacketPayload::ChunkBatchStart(_)
        | PacketPayload::ChunkBatchFinished(_)
        | PacketPayload::LightUpdate(_) => PacketKind::Chunk,
        _ => PacketKind::Other,
    }
}

impl QueuedPacket {
    pub(crate) fn count(&self) -> usize {
        match self {
            Self::Run(run) => usize::try_from(run.count).unwrap_or(usize::MAX),
            _ => 1,
        }
    }

    pub(crate) fn byte_len(&self) -> usize {
        match self {
            Self::Encoded(encoded) => encoded.packet.len(),
            Self::Run(run) => run.records.len(),
            _ => 0,
        }
    }

    pub fn kind(&self) -> PacketKind {
        match self {
            Self::Payload(payload) => payload_kind(payload),
            Self::Encoded(encoded) => encoded.kind,
            Self::Run(run) => run.kind,
            Self::Records(_) | Self::Crowd(_) => PacketKind::Replication,
            Self::PlayerChat(_) | Self::Disconnect { .. } => PacketKind::Other,
        }
    }
}

impl From<PacketPayload> for QueuedPacket {
    fn from(payload: PacketPayload) -> Self {
        let kind = payload_kind(&payload);
        match payload {
            PacketPayload::ChunkLoad { packet, life, .. }
            | PacketPayload::Commands { packet, life } => {
                Self::Encoded(EncodedPacket { kind, life, packet })
            }
            PacketPayload::PlayerInfo(packet)
            | PacketPayload::OwnEntityState(packet)
            | PacketPayload::Scenery { packet, .. } => Self::Encoded(EncodedPacket {
                kind,
                life: PacketLife::Dispatch,
                packet,
            }),
            PacketPayload::Replication(records) => Self::Records(records),
            PacketPayload::Crowd(picks) => Self::Crowd(picks),
            PacketPayload::Disconnect { cause, reason } => Self::Disconnect { cause, reason },
            payload => Self::Payload(payload),
        }
    }
}
