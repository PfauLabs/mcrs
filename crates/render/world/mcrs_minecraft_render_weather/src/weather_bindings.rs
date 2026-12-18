use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WeatherFrameUniform {
    pub clip_from_relative: [f32; 16],
    pub camera_section: [i32; 4],
    pub camera_offset_time: [f32; 4],
    pub fog_color_flash: [f32; 4],
    pub fog_ramps: [f32; 4],
    pub overlay_params: [f32; 4],
}

pub const WEATHER_FRAME_SIZE: u64 = size_of::<WeatherFrameUniform>() as u64;

const _: () = assert!(WEATHER_FRAME_SIZE == 144);
const _: () = assert!(WEATHER_FRAME_SIZE.is_multiple_of(16));

pub struct WeatherFrameEntries<'a> {
    pub frame: &'a Buffer,
    pub depth: &'a TextureView,
    pub depth_sampler: &'a Sampler,
}

impl<'a> WeatherFrameEntries<'a> {
    pub const FRAME: u32 = 0;
    pub const DEPTH: u32 = 1;
    pub const DEPTH_SAMPLER: u32 = 2;

    #[must_use]
    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "weather frame",
            &[
                uniform_buffer_sized(false, NonZeroU64::new(WEATHER_FRAME_SIZE))
                    .build(Self::FRAME, ShaderStages::VERTEX_FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::DEPTH, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering)
                    .build(Self::DEPTH_SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    #[must_use]
    pub fn entries(self) -> [BindGroupEntry<'a>; 3] {
        [
            BindGroupEntry {
                binding: Self::FRAME,
                resource: self.frame.as_entire_binding(),
            },
            BindGroupEntry {
                binding: Self::DEPTH,
                resource: BindingResource::TextureView(self.depth),
            },
            BindGroupEntry {
                binding: Self::DEPTH_SAMPLER,
                resource: BindingResource::Sampler(self.depth_sampler),
            },
        ]
    }
}

pub struct WeatherTextureEntries<'a> {
    pub texture: &'a TextureView,
    pub sampler: &'a Sampler,
}

impl<'a> WeatherTextureEntries<'a> {
    pub const TEXTURE: u32 = 0;
    pub const SAMPLER: u32 = 1;

    #[must_use]
    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "weather texture",
            &[
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::TEXTURE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering).build(Self::SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    #[must_use]
    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::TEXTURE,
                resource: BindingResource::TextureView(self.texture),
            },
            BindGroupEntry {
                binding: Self::SAMPLER,
                resource: BindingResource::Sampler(self.sampler),
            },
        ]
    }
}
