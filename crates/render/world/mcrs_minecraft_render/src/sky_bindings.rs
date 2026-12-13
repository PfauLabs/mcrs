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

pub(crate) struct SkyViewEntries<'a> {
    pub view: &'a Buffer,
    pub sky: &'a Buffer,
}

impl<'a> SkyViewEntries<'a> {
    pub const VIEW: u32 = 0;
    pub const SKY: u32 = 1;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "sky view",
            &[
                uniform_buffer_sized(true, Some(ViewUniform::min_size()))
                    .build(Self::VIEW, ShaderStages::VERTEX_FRAGMENT),
                uniform_buffer_sized(false, NonZeroU64::new(SKY_SIZE))
                    .build(Self::SKY, ShaderStages::VERTEX_FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::VIEW,
                resource: BindingResource::Buffer(BufferBinding {
                    buffer: self.view,
                    offset: 0,
                    size: Some(ViewUniform::min_size()),
                }),
            },
            BindGroupEntry {
                binding: Self::SKY,
                resource: self.sky.as_entire_binding(),
            },
        ]
    }
}

pub(crate) struct SkyTexturesEntries<'a> {
    pub celestials: &'a TextureView,
    pub celestial_sampler: &'a Sampler,
    pub clouds: &'a TextureView,
}

impl<'a> SkyTexturesEntries<'a> {
    pub const CELESTIALS: u32 = 0;
    pub const CELESTIAL_SAMPLER: u32 = 1;
    pub const CLOUDS: u32 = 2;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "sky textures",
            &[
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(Self::CELESTIALS, ShaderStages::VERTEX_FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(Self::CELESTIAL_SAMPLER, ShaderStages::VERTEX_FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::CLOUDS, ShaderStages::VERTEX_FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 3] {
        [
            BindGroupEntry {
                binding: Self::CELESTIALS,
                resource: BindingResource::TextureView(self.celestials),
            },
            BindGroupEntry {
                binding: Self::CELESTIAL_SAMPLER,
                resource: BindingResource::Sampler(self.celestial_sampler),
            },
            BindGroupEntry {
                binding: Self::CLOUDS,
                resource: BindingResource::TextureView(self.clouds),
            },
        ]
    }
}
