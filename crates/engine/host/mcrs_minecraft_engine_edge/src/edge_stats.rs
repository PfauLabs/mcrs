use bevy_ecs::message::Message;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_network::PoolWork;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeStats {
    pub viewers: usize,
    pub queued_columns: usize,
    pub awaited_columns: usize,
    pub streams: usize,
    pub versions: usize,
    pub version_bytes: usize,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnPack(pub PoolWork);
