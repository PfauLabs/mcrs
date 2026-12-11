use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_layout::RECONSTRUCTION_SIZE;

pub(crate) mod gbuffer {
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

    pub struct Entries<'a> {
        pub albedo_ao: &'a TextureView,
        pub normal_motion: &'a TextureView,
        pub light: &'a TextureView,
        pub depth: &'a TextureView,
        pub reconstruction: &'a Buffer,
        pub nearest: &'a Sampler,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "deferred gbuffer",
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
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 6] {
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
        ]
    }
}

pub mod present {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, ShaderStages,
        TextureSampleType, TextureView, texture_2d,
    };

    pub const WORLD: u32 = 0;

    pub struct Entries<'a> {
        pub world: &'a TextureView,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "present",
            &[texture_2d(TextureSampleType::Float { filterable: false })
                .build(WORLD, ShaderStages::FRAGMENT)],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 1] {
        [BindGroupEntry {
            binding: WORLD,
            resource: BindingResource::TextureView(entries.world),
        }]
    }
}
