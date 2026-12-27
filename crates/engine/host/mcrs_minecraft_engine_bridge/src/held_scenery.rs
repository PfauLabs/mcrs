use bevy_ecs::message::Message;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol::{Decode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundMapItemData, ClientboundPing, ClientboundRemoveEntities,
};
use mcrs_voxel::ColumnPos;

use crate::queued_packet::QueuedPacket;

const MAX_HELD_BYTES: usize = 4 * mcrs_minecraft_network::MAX_QUEUED_BYTES_PER_SOCKET;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneryPlace {
    Column(ColumnPos),
    Map(Option<ColumnPos>),
    AfterView,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneryReport {
    Joined { join: u32 },
    Held { place: SceneryPlace, bytes: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionScenery {
    pub session: PlayerSession,
    pub report: SceneryReport,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct SceneryRelease {
    pub session: PlayerSession,
    pub join: u32,
    pub part: ReleasedPart,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReleasedPart {
    Place(SceneryPlace),
    All,
    Ping(ClientboundPing),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SceneryKind {
    Column(ColumnPos),
    MapData(Option<ColumnPos>),
    Removal,
    OwnState,
}

impl SceneryKind {
    pub(crate) fn of(data: &PacketPayload) -> Option<Self> {
        let (column, mut packet) = match data {
            PacketPayload::OwnEntityState(packet) => (None, &packet[..]),
            PacketPayload::Scenery { column, packet } => (Some(*column), &packet[..]),
            _ => return None,
        };
        let id = VarInt::decode(&mut packet).ok().map(|VarInt(id)| id);
        Some(match (column, id) {
            (column, Some(ClientboundMapItemData::ID)) => Self::MapData(column),
            (Some(column), _) => Self::Column(column),
            (None, Some(ClientboundRemoveEntities::ID)) => Self::Removal,
            (None, _) => Self::OwnState,
        })
    }
}

#[derive(Default)]
pub(crate) struct HeldScenery {
    join: u32,
    phase: Phase,
    packets: Vec<HeldPacket>,
    bytes: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Passing,
    Holding,
    HoldingInOrder,
}

struct HeldPacket {
    place: SceneryPlace,
    packet: QueuedPacket,
}

impl HeldScenery {
    pub(crate) fn begin(&mut self) -> u32 {
        self.join = self.join.wrapping_add(1);
        self.phase = Phase::Holding;
        self.bytes = 0;
        self.join
    }

    pub(crate) fn is_join(&self, join: u32) -> bool {
        self.join == join
    }

    pub(crate) fn place_of(&mut self, kind: SceneryKind) -> Option<SceneryPlace> {
        match (self.phase, kind) {
            (Phase::Passing, _) => None,
            (Phase::HoldingInOrder, _) => Some(SceneryPlace::AfterView),
            (Phase::Holding, SceneryKind::MapData(column)) => Some(SceneryPlace::Map(column)),
            (Phase::Holding, SceneryKind::Column(column)) => Some(SceneryPlace::Column(column)),
            (Phase::Holding, SceneryKind::Removal) if self.holds_column() => {
                self.phase = Phase::HoldingInOrder;
                Some(SceneryPlace::AfterView)
            }
            (Phase::Holding, SceneryKind::Removal | SceneryKind::OwnState) => None,
        }
    }

    fn holds_column(&self) -> bool {
        self.packets
            .iter()
            .any(|held| matches!(held.place, SceneryPlace::Column(_)))
    }

    pub(crate) fn hold(&mut self, place: SceneryPlace, packet: QueuedPacket) {
        self.bytes = self.bytes.saturating_add(packet.byte_len());
        self.packets.push(HeldPacket { place, packet });
    }

    pub(crate) fn is_full(&self) -> bool {
        self.bytes > MAX_HELD_BYTES
    }

    pub(crate) fn take_place(&mut self, place: SceneryPlace) -> impl Iterator<Item = QueuedPacket> {
        self.packets
            .extract_if(.., move |held| held.place == place)
            .map(|held| held.packet)
    }

    pub(crate) fn take_all(&mut self) -> impl Iterator<Item = QueuedPacket> + use<> {
        self.phase = Phase::Passing;
        std::mem::take(&mut self.packets)
            .into_iter()
            .map(|held| held.packet)
    }
}
