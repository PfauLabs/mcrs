use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;

#[derive(Resource, Clone, Copy, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Brightness(pub f32);

impl Default for Brightness {
    fn default() -> Self {
        Self(0.5)
    }
}
