use crate::layout_773::PARTICLES_773;
use crate::particle::ParticleTable;

pub const LEVEL_PARTICLES_HEAD_774: usize = 46;

pub const PARTICLES_774: ParticleTable = PARTICLES_773;

#[must_use]
pub fn serializer_774(id: i32) -> Option<i32> {
    match id {
        0..=21 => Some(id),
        23 => Some(22),
        25..=28 => Some(id.saturating_sub(2)),
        30 => Some(27),
        32..=42 => Some(id.saturating_sub(4)),
        _ => None,
    }
}
