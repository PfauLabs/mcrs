use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_layout::RECONSTRUCTION_SIZE;

pub(crate) mod transparency {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Sampler, SamplerBindingType,
        ShaderStages, TextureSampleType, TextureView, sampler, texture_2d,
    };

    pub const SKY_IMAGE: u32 = 6;
    pub const CLOUD_IMAGE: u32 = 7;
    pub const CLOUD_DEPTH: u32 = 8;
    pub const CLOUD_NEAREST: u32 = 9;

    pub struct Entries<'a> {
        pub sky_image: &'a TextureView,
        pub cloud_image: &'a TextureView,
        pub cloud_depth: &'a TextureView,
        pub cloud_nearest: &'a Sampler,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "improved transparency",
            &[
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(SKY_IMAGE, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(CLOUD_IMAGE, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(CLOUD_DEPTH, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering)
                    .build(CLOUD_NEAREST, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 4] {
        [
            BindGroupEntry {
                binding: SKY_IMAGE,
                resource: BindingResource::TextureView(entries.sky_image),
            },
            BindGroupEntry {
                binding: CLOUD_IMAGE,
                resource: BindingResource::TextureView(entries.cloud_image),
            },
            BindGroupEntry {
                binding: CLOUD_DEPTH,
                resource: BindingResource::TextureView(entries.cloud_depth),
            },
            BindGroupEntry {
                binding: CLOUD_NEAREST,
                resource: BindingResource::Sampler(entries.cloud_nearest),
            },
        ]
    }
}

pub(crate) mod transparent_gbuffer {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, NonZeroU64,
        RECONSTRUCTION_SIZE, Sampler, SamplerBindingType, ShaderStages, TextureSampleType,
        TextureView, sampler, texture_2d, uniform_buffer_sized,
    };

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

    pub struct Entries<'a> {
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

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "deferred gbuffer with improved transparency",
            &[
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(ALBEDO_AO, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(NORMAL_MOTION, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(LIGHT, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(DEPTH, ShaderStages::FRAGMENT),
                uniform_buffer_sized(false, NonZeroU64::new(RECONSTRUCTION_SIZE))
                    .build(RECONSTRUCTION, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering).build(NEAREST, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(SKY_IMAGE, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(CLOUD_IMAGE, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(CLOUD_DEPTH, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering)
                    .build(CLOUD_NEAREST, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 10] {
        [
            BindGroupEntry {
                binding: ALBEDO_AO,
                resource: BindingResource::TextureView(entries.albedo_ao),
            },
            BindGroupEntry {
                binding: NORMAL_MOTION,
                resource: BindingResource::TextureView(entries.normal_motion),
            },
            BindGroupEntry {
                binding: LIGHT,
                resource: BindingResource::TextureView(entries.light),
            },
            BindGroupEntry {
                binding: DEPTH,
                resource: BindingResource::TextureView(entries.depth),
            },
            BindGroupEntry {
                binding: RECONSTRUCTION,
                resource: entries.reconstruction.as_entire_binding(),
            },
            BindGroupEntry {
                binding: NEAREST,
                resource: BindingResource::Sampler(entries.nearest),
            },
            BindGroupEntry {
                binding: SKY_IMAGE,
                resource: BindingResource::TextureView(entries.sky_image),
            },
            BindGroupEntry {
                binding: CLOUD_IMAGE,
                resource: BindingResource::TextureView(entries.cloud_image),
            },
            BindGroupEntry {
                binding: CLOUD_DEPTH,
                resource: BindingResource::TextureView(entries.cloud_depth),
            },
            BindGroupEntry {
                binding: CLOUD_NEAREST,
                resource: BindingResource::Sampler(entries.cloud_nearest),
            },
        ]
    }
}
