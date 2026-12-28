use bevy_ecs::prelude::Resource;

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
}
