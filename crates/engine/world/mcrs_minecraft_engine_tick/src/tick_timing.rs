use bevy_ecs::resource::Resource;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickTiming {
    pub average_nanos: u64,
    pub median_nanos: u64,
    pub p95_nanos: u64,
    pub p99_nanos: u64,
}
