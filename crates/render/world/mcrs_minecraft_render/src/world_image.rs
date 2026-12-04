use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureView};
use bevy::render::renderer::RenderDevice;

use crate::attachment::attachment;

pub(crate) const WORLD_IMAGE_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

pub(crate) fn world_image(size: UVec2, device: &RenderDevice) -> TextureView {
    attachment("world image", size, WORLD_IMAGE_FORMAT, device).create_view(&default())
}
