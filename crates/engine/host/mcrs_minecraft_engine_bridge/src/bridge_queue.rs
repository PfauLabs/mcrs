use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::component::Component;
use bytes::Bytes;
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind};
use mcrs_minecraft_protocol::frame::{PacketLife, Subjects};

use crate::payload_text::{Encoding, PacketBuffer, Texts};
use crate::player_chat_index::PlayerChatIndex;
use mcrs_minecraft_engine_bus::{CrowdPicks, DisconnectCause, OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape_codec::write_text;
use tracing::warn;

#[derive(Component, Default)]
pub struct OutboundQueue {
    pub(crate) packets: VecDeque<QueuedPacket>,
    pub(crate) chat_index: PlayerChatIndex,
    write_time: Duration,
}

impl OutboundQueue {
    pub fn push(
        &mut self,
        pkt: OutboundPlayerPacket,
        names: Option<RegistryNames<'_>>,
    ) -> mcrs_minecraft_protocol::Result<()> {
        let mut data = pkt.data;
        let mut scratch = <[Vec<u8>; 3]>::default();
        let mut texts = Texts {
            names: &names,
            scratch: &mut scratch,
        };
        let packet = match texts.list(&mut data) {
            Encoding::AtWrite => QueuedPacket::unencoded(data),
            Encoding::AtOnce => encode_once(
                &mut PacketBuffer::default(),
                data,
                &mut texts,
                &mut BridgeTelemetry::default(),
            )?,
        };
        self.push_queued(packet);
        Ok(())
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
        reason: Option<Bytes>,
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

impl QueuedPacket {
    pub(crate) fn unencoded(payload: PacketPayload) -> Self {
        let kind = payload_kind(&payload);
        match payload {
            PacketPayload::ChunkLoad { packet, life, .. }
            | PacketPayload::Commands { packet, life } => {
                Self::Encoded(EncodedPacket { kind, life, packet })
            }
            PacketPayload::PlayerInfo(packet) | PacketPayload::OwnEntityState(packet) => {
                Self::Encoded(EncodedPacket {
                    kind,
                    life: PacketLife::Dispatch,
                    packet,
                })
            }
            PacketPayload::Replication(records) => Self::Records(records),
            PacketPayload::Crowd(picks) => Self::Crowd(picks),
            payload => Self::Payload(payload),
        }
    }
}

pub(crate) fn encode_once(
    buffer: &mut PacketBuffer,
    payload: PacketPayload,
    texts: &mut Texts<'_>,
    telemetry: &mut BridgeTelemetry,
) -> mcrs_minecraft_protocol::Result<QueuedPacket> {
    let payload = match payload {
        PacketPayload::Disconnect { cause, reason } => {
            let [scratch, ..] = &mut *texts.scratch;
            let reason = write_text(&reason, texts.names, scratch)
                .map(|reason| Bytes::copy_from_slice(reason.as_bytes()))
                .inspect_err(|error| warn!("a disconnect reason did not encode: {error:#}"))
                .ok();
            return Ok(QueuedPacket::Disconnect { cause, reason });
        }
        PacketPayload::PlayerChat(chat) => {
            let body = texts.chat_body(&chat, &mut buffer.0)?;
            telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
            return Ok(QueuedPacket::PlayerChat(body));
        }
        payload => match QueuedPacket::unencoded(payload) {
            QueuedPacket::Payload(payload) => payload,
            queued => return Ok(queued),
        },
    };
    let kind = payload_kind(&payload);
    buffer.0.clear();
    texts.write_packet(buffer, payload)?;
    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
    Ok(QueuedPacket::Encoded(EncodedPacket {
        kind,
        life: PacketLife::Dispatch,
        packet: Bytes::copy_from_slice(&buffer.0),
    }))
}
