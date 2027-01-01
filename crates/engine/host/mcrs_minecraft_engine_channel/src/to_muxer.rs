use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_engine_tile_delta::TileDeltas;
use mcrs_minecraft_engine_packet_events::PacketIds;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_replication::ReplicationData;

use crate::command_handoff::CommandHandoff;
use mcrs_minecraft_engine_bus::{
    BlockActionAck, ColumnChange, ColumnVersion, OutboundPlayerPacket, PlayerView, ViewerPosition,
};
use mcrs_minecraft_engine_player_flow::Departure;
use mcrs_minecraft_engine_player_flow::OrderedPlayer;
use mcrs_minecraft_engine_tab_list::TabReport;

#[derive(Message, Clone, Copy, Debug)]
pub struct DimOpened {
    pub dim: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct DimClosed {
    pub dim: Entity,
}

#[derive(Message)]
pub struct DimDelivered {
    pub dim: Entity,
    pub client: ClientOutput,
    pub departures: Vec<RoutedDeparture>,
    pub unobserved: PacketIds,
}

#[derive(Clone, Debug, Default)]
pub struct DimColumns {
    pub views: Vec<PlayerView>,
    pub versions: Vec<ColumnVersion>,
    pub changes: Vec<ColumnChange>,
    pub positions: Vec<ViewerPosition>,
    pub acks: Vec<BlockActionAck>,
}

impl DimColumns {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.views.is_empty()
            && self.versions.is_empty()
            && self.changes.is_empty()
            && self.positions.is_empty()
            && self.acks.is_empty()
    }
}

#[derive(Default)]
pub struct ClientOutput {
    pub packets: Vec<OutboundPlayerPacket>,
    pub left: Vec<PlayerSession>,
    pub released: Vec<PlayerSession>,
    pub tab: TabReport,
    pub tiles: TileDeltas<ReplicationData>,
    pub orders: Vec<OrderedPlayer>,
    pub handoffs: Vec<CommandHandoff>,
    pub columns: DimColumns,
}

impl ClientOutput {
    pub fn append(&mut self, other: Self) {
        self.packets.extend(other.packets);
        self.left.extend(other.left);
        self.released.extend(other.released);
        self.tab.append(other.tab);
        self.tiles.tiles.extend(other.tiles.tiles);
        self.orders.extend(other.orders);
        self.handoffs.extend(other.handoffs);
        self.columns.views.extend(other.columns.views);
        self.columns.versions.extend(other.columns.versions);
        self.columns.changes.extend(other.columns.changes);
        self.columns.positions.extend(other.columns.positions);
        self.columns.acks.extend(other.columns.acks);
    }
}

pub struct RoutedDeparture {
    pub departure: Departure,
    pub destination: Option<Entity>,
}
