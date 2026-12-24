use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_engine_tile_delta::TileDeltas;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_replication::ReplicationData;

use crate::command_handoff::CommandHandoff;
use mcrs_minecraft_engine_bus::{
    BlockActionAck, ColumnChange, ColumnVersion, OutboundPlayerPacket, PlayerView, ViewerPosition,
};
use mcrs_minecraft_engine_player_flow::Departure;
use mcrs_minecraft_engine_player_flow::OrderedPlayer;
use mcrs_minecraft_engine_shared::{OutboundGameMode, OutboundListing};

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
}

#[derive(Default)]
pub struct ClientOutput {
    pub packets: Vec<OutboundPlayerPacket>,
    pub left: Vec<PlayerSession>,
    pub released: Vec<PlayerSession>,
    pub game_modes: Vec<OutboundGameMode>,
    pub listings: Vec<OutboundListing>,
    pub tiles: TileDeltas<ReplicationData>,
    pub orders: Vec<OrderedPlayer>,
    pub handoffs: Vec<CommandHandoff>,
    pub views: Vec<PlayerView>,
    pub column_versions: Vec<ColumnVersion>,
    pub column_changes: Vec<ColumnChange>,
    pub positions: Vec<ViewerPosition>,
    pub block_acks: Vec<BlockActionAck>,
}

impl ClientOutput {
    pub fn append(&mut self, other: Self) {
        self.packets.extend(other.packets);
        self.left.extend(other.left);
        self.released.extend(other.released);
        self.game_modes.extend(other.game_modes);
        self.listings.extend(other.listings);
        self.tiles.tiles.extend(other.tiles.tiles);
        self.orders.extend(other.orders);
        self.handoffs.extend(other.handoffs);
        self.views.extend(other.views);
        self.column_versions.extend(other.column_versions);
        self.column_changes.extend(other.column_changes);
        self.positions.extend(other.positions);
        self.block_acks.extend(other.block_acks);
    }
}

pub struct RoutedDeparture {
    pub departure: Departure,
    pub destination: Option<Entity>,
}
