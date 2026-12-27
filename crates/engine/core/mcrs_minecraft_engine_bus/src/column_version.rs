use bevy_ecs::message::Message;
use mcrs_minecraft_protocol::PackedPacket;
use mcrs_voxel::ColumnPos;

use crate::column_request::SubscriptionId;

#[derive(Message, Clone, Debug)]
pub struct ColumnVersion {
    pub column: ColumnPos,
    pub subscription: SubscriptionId,
    pub packet: PackedPacket,
}
