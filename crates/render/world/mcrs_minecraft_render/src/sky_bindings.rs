use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, texture_2d_array, uniform_buffer_sized,
};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, BufferBinding, Sampler,
    SamplerBindingType, ShaderStages, ShaderType, TextureSampleType, TextureView,
};
use bevy::render::view::ViewUniform;

use mcrs_minecraft_render_layout::SKY_SIZE;

pub(crate) mod sky_view {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, BufferBinding,
        NonZeroU64, SKY_SIZE, ShaderStages, ShaderType, ViewUniform, uniform_buffer_sized,
    };

    pub const VIEW: u32 = 0;
    pub const SKY: u32 = 1;

    pub struct Entries<'a> {
        pub view: &'a Buffer,
        pub sky: &'a Buffer,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "sky view",
            &[
                uniform_buffer_sized(true, Some(ViewUniform::min_size()))
                    .build(VIEW, ShaderStages::VERTEX_FRAGMENT),
                uniform_buffer_sized(false, NonZeroU64::new(SKY_SIZE))
                    .build(SKY, ShaderStages::VERTEX_FRAGMENT),
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 2] {
        [
            BindGroupEntry {
                binding: VIEW,
                resource: BindingResource::Buffer(BufferBinding {
                    buffer: entries.view,
                    offset: 0,
                    size: Some(ViewUniform::min_size()),
                }),
            },
            BindGroupEntry {
                binding: SKY,
                resource: entries.sky.as_entire_binding(),
            },
        ]
    }
}

pub(crate) mod sky_textures {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Sampler, SamplerBindingType,
        ShaderStages, TextureSampleType, TextureView, sampler, texture_2d, texture_2d_array,
    };

    pub const CELESTIALS: u32 = 0;
    pub const CELESTIAL_SAMPLER: u32 = 1;
    pub const CLOUDS: u32 = 2;

    pub struct Entries<'a> {
        pub celestials: &'a TextureView,
        pub celestial_sampler: &'a Sampler,
        pub clouds: &'a TextureView,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "sky textures",
            &[
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(CELESTIALS, ShaderStages::VERTEX_FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(CELESTIAL_SAMPLER, ShaderStages::VERTEX_FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(CLOUDS, ShaderStages::VERTEX_FRAGMENT),
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 3] {
        [
            BindGroupEntry {
                binding: CELESTIALS,
                resource: BindingResource::TextureView(entries.celestials),
            },
            BindGroupEntry {
                binding: CELESTIAL_SAMPLER,
                resource: BindingResource::Sampler(entries.celestial_sampler),
            },
            BindGroupEntry {
                binding: CLOUDS,
                resource: BindingResource::TextureView(entries.clouds),
            },
        ]
    }
}
