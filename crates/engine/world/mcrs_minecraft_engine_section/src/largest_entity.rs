use bevy_ecs::prelude::Resource;
use bevy_math::DVec3;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct LargestEntity {
    pub width: f32,
    pub height: f32,
}

impl LargestEntity {
    pub fn grow(&mut self, width: f32, height: f32) {
        self.width = self.width.max(width);
        self.height = self.height.max(height);
    }

    #[must_use]
    pub fn reaching(&self, low: DVec3, high: DVec3) -> (DVec3, DVec3) {
        let half = f64::from(self.width) / 2.0;
        (
            low - DVec3::new(half, f64::from(self.height), half),
            high + DVec3::new(half, 0.0, half),
        )
    }
}
