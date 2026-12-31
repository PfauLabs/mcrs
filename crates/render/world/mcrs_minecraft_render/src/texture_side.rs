use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::renderer::RenderDevice;

const LEAST_TEXTURE_SIDE: u32 = 2048;

#[must_use]
pub fn texture_side(device: Option<&RenderDevice>) -> u32 {
    device.map_or(LEAST_TEXTURE_SIDE, |device| {
        device.limits().max_texture_dimension_2d
    })
}

#[must_use]
pub fn layered_image(
    (width, height): (u32, u32),
    layers: u32,
    pixels: Vec<u8>,
    sampler: ImageSampler,
) -> Image {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: layers,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = sampler;
    image
}
