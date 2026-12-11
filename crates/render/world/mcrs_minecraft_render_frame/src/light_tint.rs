use bevy::prelude::*;
use bevy::render::render_resource::{BindGroup, BindGroupLayoutDescriptor};

#[derive(Resource)]
pub struct LightTint {
    pub layout: BindGroupLayoutDescriptor,
    pub bind_group: Option<BindGroup>,
}
