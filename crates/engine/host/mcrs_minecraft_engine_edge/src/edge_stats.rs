use bevy_ecs::resource::Resource;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeStats {
    pub viewers: usize,
    pub queued_columns: usize,
    pub awaited_columns: usize,
    pub streams: usize,
    pub versions: usize,
    pub version_bytes: usize,
}
