use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_layout::RECONSTRUCTION_SIZE;

pub(crate) struct TransparencyEntries<'a> {
    pub sky_image: &'a TextureView,
    pub cloud_image: &'a TextureView,
    pub cloud_depth: &'a TextureView,
    pub cloud_nearest: &'a Sampler,
}

impl<'a> TransparencyEntries<'a> {
    pub const SKY_IMAGE: u32 = 6;
    pub const CLOUD_IMAGE: u32 = 7;
    pub const CLOUD_DEPTH: u32 = 8;
    pub const CLOUD_NEAREST: u32 = 9;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "improved transparency",
            &[
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::SKY_IMAGE, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::CLOUD_IMAGE, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::CLOUD_DEPTH, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering)
                    .build(Self::CLOUD_NEAREST, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 4] {
        [
            BindGroupEntry {
                binding: Self::SKY_IMAGE,
                resource: BindingResource::TextureView(self.sky_image),
            },
            BindGroupEntry {
                binding: Self::CLOUD_IMAGE,
                resource: BindingResource::TextureView(self.cloud_image),
            },
            BindGroupEntry {
                binding: Self::CLOUD_DEPTH,
                resource: BindingResource::TextureView(self.cloud_depth),
            },
            BindGroupEntry {
                binding: Self::CLOUD_NEAREST,
                resource: BindingResource::Sampler(self.cloud_nearest),
            },
        ]
    }
}

pub(crate) struct TransparentGbufferEntries<'a> {
    pub albedo_ao: &'a TextureView,
    pub normal_motion: &'a TextureView,
    pub light: &'a TextureView,
    pub depth: &'a TextureView,
    pub reconstruction: &'a Buffer,
    pub nearest: &'a Sampler,
    pub sky_image: &'a TextureView,
    pub cloud_image: &'a TextureView,
    pub cloud_depth: &'a TextureView,
    pub cloud_nearest: &'a Sampler,
}

impl<'a> TransparentGbufferEntries<'a> {
    pub const ALBEDO_AO: u32 = 0;
    pub const NORMAL_MOTION: u32 = 1;
    pub const LIGHT: u32 = 2;
    pub const DEPTH: u32 = 3;
    pub const RECONSTRUCTION: u32 = 4;
    pub const NEAREST: u32 = 5;
    pub const SKY_IMAGE: u32 = 6;
    pub const CLOUD_IMAGE: u32 = 7;
    pub const CLOUD_DEPTH: u32 = 8;
    pub const CLOUD_NEAREST: u32 = 9;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "deferred gbuffer with improved transparency",
            &[
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::ALBEDO_AO, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::NORMAL_MOTION, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::LIGHT, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::DEPTH, ShaderStages::FRAGMENT),
                uniform_buffer_sized(false, NonZeroU64::new(RECONSTRUCTION_SIZE))
                    .build(Self::RECONSTRUCTION, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering)
                    .build(Self::NEAREST, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::SKY_IMAGE, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::CLOUD_IMAGE, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::CLOUD_DEPTH, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering)
                    .build(Self::CLOUD_NEAREST, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 10] {
        [
            BindGroupEntry {
                binding: Self::ALBEDO_AO,
                resource: BindingResource::TextureView(self.albedo_ao),
            },
            BindGroupEntry {
                binding: Self::NORMAL_MOTION,
                resource: BindingResource::TextureView(self.normal_motion),
            },
            BindGroupEntry {
                binding: Self::LIGHT,
                resource: BindingResource::TextureView(self.light),
            },
            BindGroupEntry {
                binding: Self::DEPTH,
                resource: BindingResource::TextureView(self.depth),
            },
            BindGroupEntry {
                binding: Self::RECONSTRUCTION,
                resource: self.reconstruction.as_entire_binding(),
            },
            BindGroupEntry {
                binding: Self::NEAREST,
                resource: BindingResource::Sampler(self.nearest),
            },
            BindGroupEntry {
                binding: Self::SKY_IMAGE,
                resource: BindingResource::TextureView(self.sky_image),
            },
            BindGroupEntry {
                binding: Self::CLOUD_IMAGE,
                resource: BindingResource::TextureView(self.cloud_image),
            },
            BindGroupEntry {
                binding: Self::CLOUD_DEPTH,
                resource: BindingResource::TextureView(self.cloud_depth),
            },
            BindGroupEntry {
                binding: Self::CLOUD_NEAREST,
                resource: BindingResource::Sampler(self.cloud_nearest),
            },
        ]
    }
}
