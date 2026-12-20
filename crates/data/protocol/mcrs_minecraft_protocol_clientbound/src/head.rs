use glam::DVec3;
use uuid::Uuid;

pub const UUID_BYTES: usize = size_of::<Uuid>();
pub const POSITION_BYTES: usize = size_of::<DVec3>();
pub const KNOCKBACK_BYTES: usize = size_of::<DVec3>();
pub const EXPLOSION_CENTER_BYTES: usize = size_of::<DVec3>();
pub const EXPLOSION_SIZE_BYTES: usize = size_of::<f32>() + size_of::<i32>();
pub const EXPLOSION_HEAD_BYTES: usize = EXPLOSION_CENTER_BYTES + EXPLOSION_SIZE_BYTES;
pub const TELEPORT_MOTION_BYTES: usize = 2 * size_of::<DVec3>();
