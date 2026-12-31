use bytes::Bytes;
use mcrs_minecraft_engine_bus::{CrowdPicks, DisconnectCause, PacketPayload};
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind};
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_protocol::PackedPacket;
use mcrs_minecraft_protocol::frame::{PacketLife, Subjects};
use tracing::warn;

use crate::crowd_batches::CrowdBatches;
use crate::payload_text::{PacketBuffer, Texts};

#[derive(Clone, Debug)]
pub enum QueuedPacket {
    Payload(PacketPayload),
    Encoded(EncodedPacket),
    Column(PackedPacket),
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

    pub(crate) fn source(&self) -> Option<&Bytes> {
        match self {
            Self::Encoded(encoded) => Some(&encoded.packet),
            Self::Column(packet) => Some(packet.bytes()),
            Self::Run(run) => Some(&run.records),
            Self::PlayerChat(body) => Some(body),
            Self::Payload(_) | Self::Records(_) | Self::Crowd(_) | Self::Disconnect { .. } => None,
        }
    }

    pub(crate) fn byte_len(&self, batches: &CrowdBatches) -> usize {
        match self {
            Self::Encoded(encoded) => encoded.packet.len(),
            Self::Column(packet) => packet.unpacked_len(),
            Self::Run(run) => run.records.len(),
            Self::Records(chunks) => chunks.iter().map(Bytes::len).sum(),
            Self::PlayerChat(body) => body.len(),
            Self::Disconnect { reason, .. } => reason.as_ref().map_or(0, Bytes::len),
            Self::Crowd(CrowdPicks { batch, picks }) => batches
                .get(*batch)
                .map_or(0, |batch| batch.picked_bytes(picks)),
            Self::Payload(_) => 0,
        }
    }

    pub(crate) fn begins_level(&self) -> bool {
        matches!(
            self,
            Self::Payload(PacketPayload::PlayerLogin(_) | PacketPayload::Respawn(_))
        )
    }

    pub(crate) fn is_barrier(&self) -> bool {
        self.begins_level() || matches!(self, Self::Disconnect { .. })
    }

    pub fn kind(&self) -> PacketKind {
        match self {
            Self::Payload(payload) => payload_kind(payload),
            Self::Encoded(encoded) => encoded.kind,
            Self::Column(_) => PacketKind::Chunk,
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
            PacketPayload::ChunkLoad { packet, .. } => Self::Column(packet),
            PacketPayload::Commands { packet, life } => {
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
            payload => Self::Payload(payload),
        }
    }
}

pub(crate) fn encode_once(
    buffer: &mut PacketBuffer,
    payload: PacketPayload,
    texts: &mut Texts<'_>,
    telemetry: &mut BridgeTelemetry,
) -> Result<QueuedPacket, mcrs_minecraft_protocol::PacketError> {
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
