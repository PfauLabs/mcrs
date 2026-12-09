use bevy_ecs::resource::Resource;
use mcrs_minecraft_anvil::RecordCompression;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChunkRecordCompression(pub RecordCompression);
