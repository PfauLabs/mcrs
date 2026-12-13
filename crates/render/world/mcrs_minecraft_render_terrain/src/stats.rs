use std::sync::atomic::AtomicU32;

use bevy::prelude::Resource;
pub const VERTICES_PER_QUAD: u32 = 6;

#[derive(Resource, Default)]
pub struct FrameCounts {
    pub terrain_draws: AtomicU32,
    pub sky_draws: AtomicU32,
    pub upload_bytes: AtomicU32,
}
