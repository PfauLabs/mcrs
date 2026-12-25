use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_world::segment_entry;

use crate::ProjectileFamily;

pub const MAX_MARGIN: f32 = 0.3;

const MARGIN_START: u32 = 2;
const MARGIN_TICKS: f32 = 20.0;

#[must_use]
pub fn hit_margin(age: u32) -> f64 {
    let ticks = age.saturating_sub(MARGIN_START) as f32;
    f64::from((ticks / MARGIN_TICKS).min(MAX_MARGIN))
}

#[must_use]
pub fn body_hit(
    family: ProjectileFamily,
    from: DVec3,
    displacement: DVec3,
    bounds: &Aabb,
    margin: f64,
    clear: impl Fn(DVec3, DVec3) -> bool,
) -> Option<DVec3> {
    let entry = |bounds: &Aabb| {
        segment_entry(from, displacement, bounds).map(|entry| from + displacement * entry.at)
    };
    let larger = bounds.inflate(DVec3::splat(margin));
    if family == ProjectileFamily::Thrown {
        return entry(&larger);
    }
    entry(bounds).or_else(|| {
        let point = entry(&larger)?;
        let inward = bounds.min.midpoint(bounds.max) - point;
        let reached = segment_entry(point, inward, bounds)?;
        clear(point, point + inward * reached.at).then_some(point)
    })
}
