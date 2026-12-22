use bevy::prelude::*;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WorldLight {
    pub ambient: [f32; 4],
    pub sky_light: [f32; 4],
    pub block_light: [f32; 4],
    pub world_darkness: f32,
}

impl WorldLight {
    #[must_use]
    pub fn darkness_tint(&self) -> [f32; 3] {
        mcrs_minecraft_fog::darkness_tint(self.world_darkness)
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldLightSystems;
