use bevy_ecs::prelude::Resource;
use bevy_math::DVec3;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct LargestEntity {
    pub width: f32,
    pub height: f32,
    pub depth: f32,
}

impl LargestEntity {
    pub fn grow(&mut self, width: f32, height: f32, depth: f32) {
        self.width = self.width.max(width);
        self.height = self.height.max(height);
        self.depth = self.depth.max(depth);
    }

    #[must_use]
    pub fn positions_touching(&self, low: DVec3, high: DVec3) -> (DVec3, DVec3) {
        let half = f64::from(self.width) / 2.0;
        (
            low - DVec3::new(half, f64::from(self.height), half),
            high + DVec3::new(half, f64::from(self.depth), half),
        )
    }
}
