use bevy::prelude::*;
use bevy::render::render_resource::TextureView;
use bevy::render::renderer::RenderDevice;

use mcrs_minecraft_render_format::WORLD_IMAGE_FORMAT;

use crate::attachment::attachment;

pub(crate) fn world_image(size: UVec2, device: &RenderDevice) -> TextureView {
    attachment("world image", size, WORLD_IMAGE_FORMAT, device).create_view(&default())
}
