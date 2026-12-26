use glam::DVec3;
use mcrs_voxel::BlockPos;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[derive(Debug, Default)]
pub struct ShapeChanges {
    sorted: Vec<BlockPos>,
}

impl ShapeChanges {
    pub fn add(&mut self, changed: impl IntoIterator<Item = BlockPos>) {
        self.sorted.extend(changed);
        self.sorted.sort_unstable_by_key(|at| (at.x, at.y, at.z));
        self.sorted.dedup();
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.sorted.is_empty()
    }

    pub fn clear(&mut self) {
        self.sorted.clear();
    }

    #[must_use]
    pub fn any_within(&self, distance: f64, point: DVec3) -> bool {
        let squared = distance * distance;
        let offset = |at: &BlockPos| at.as_dvec3() + DVec3::splat(0.5) - point;
        let is_far = |x: f64| x * x >= squared;
        let first = self.sorted.partition_point(|at| {
            let x = offset(at).x;
            x < 0.0 && is_far(x)
        });
        self.sorted
            .iter()
            .skip(first)
            .map(offset)
            .take_while(|offset| offset.x < 0.0 || !is_far(offset.x))
            .any(|offset| offset.length_squared() < squared)
    }
}
