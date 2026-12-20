use std::collections::VecDeque;

use bevy_ecs::component::Component;
use bytes::{Bytes, BytesMut};
use mcrs_minecraft_engine_connection::PacketKind;

use crate::player_chat_index::{PlayerChatIndex, encode_body};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};

#[derive(Component, Default)]
pub struct OutboundQueue {
    pub(crate) packets: VecDeque<QueuedPacket>,
    pub(crate) chat_index: PlayerChatIndex,
}

impl OutboundQueue {
    pub fn push(&mut self, pkt: OutboundPlayerPacket) {
        let packet = match pkt.data {
            PacketPayload::PlayerChat(chat) => match encode_body(&chat, &mut BytesMut::new()) {
                Ok(body) => QueuedPacket::PlayerChat(body),
                Err(error) => {
                    tracing::warn!("a player chat did not encode: {error:#}");
                    return;
                }
            },
            payload => QueuedPacket::from(payload),
        };
        self.push_queued(packet);
    }

    pub fn push_queued(&mut self, packet: QueuedPacket) {
        self.packets.push_back(packet);
    }

    pub fn total_len(&self) -> usize {
        self.packets.len()
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &QueuedPacket> + ExactSizeIterator {
        self.packets.iter()
    }

    pub fn drain(&mut self) -> impl Iterator<Item = QueuedPacket> + '_ {
        self.packets.drain(..)
    }
}

#[derive(Clone, Debug)]
pub enum QueuedPacket {
    Payload(PacketPayload),
    Encoded(EncodedPacket),
    Records(Vec<Bytes>),
    PlayerChat(Bytes),
}

#[derive(Clone, Debug)]
pub struct EncodedPacket {
    pub kind: PacketKind,
    pub changes_prediction: bool,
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
            Self::Records(_) | Self::PlayerChat(_) => false,
        }
    }

    pub fn kind(&self) -> PacketKind {
        match self {
            Self::Payload(payload) => payload_kind(payload),
            Self::Encoded(encoded) => encoded.kind,
            Self::Records(_) => PacketKind::Replication,
            Self::PlayerChat(_) => PacketKind::Other,
        }
    }
}

impl From<PacketPayload> for QueuedPacket {
    fn from(payload: PacketPayload) -> Self {
        let kind = payload_kind(&payload);
        let changes_prediction = payload_changes_prediction(&payload);
        match payload {
            PacketPayload::ChunkLoad { packet, .. } | PacketPayload::Commands(packet) => {
                Self::Encoded(EncodedPacket {
                    kind,
                    changes_prediction,
                    packet,
                })
            }
            PacketPayload::Replication(records) => Self::Records(records),
            payload => Self::Payload(payload),
        }
    }
}
