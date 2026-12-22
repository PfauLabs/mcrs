use bevy::prelude::*;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WorldLight {
    pub ambient: [f32; 4],
    pub sky_light: [f32; 4],
    pub block_light: [f32; 4],
    pub world_darkness: f32,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldLightSystems;
