use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;

#[derive(Resource, Clone, Copy, Debug, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct ImprovedFog(pub bool);

impl Default for ImprovedFog {
    fn default() -> Self {
        Self(true)
    }
}
