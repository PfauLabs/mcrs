use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, texture_2d_array, uniform_buffer_sized,
};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ParticleFrameUniform {
    pub clip_from_relative: [f32; 16],
    pub camera_right: [f32; 4],
    pub camera_up: [f32; 4],
}

pub(crate) const PARTICLE_FRAME_SIZE: u64 = size_of::<ParticleFrameUniform>() as u64;

const _: () = assert!(PARTICLE_FRAME_SIZE == 96);

pub(crate) struct ParticleFrameEntries<'a> {
    pub frame: &'a Buffer,
}

impl<'a> ParticleFrameEntries<'a> {
    pub const FRAME: u32 = 0;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "particle frame",
            &[
                uniform_buffer_sized(false, NonZeroU64::new(PARTICLE_FRAME_SIZE))
                    .build(Self::FRAME, ShaderStages::VERTEX),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 1] {
        [BindGroupEntry {
            binding: Self::FRAME,
            resource: self.frame.as_entire_binding(),
        }]
    }
}

pub(crate) struct ParticleTextureEntries<'a> {
    pub texture: &'a TextureView,
    pub sampler: &'a Sampler,
}

impl<'a> ParticleTextureEntries<'a> {
    pub const TEXTURE: u32 = 0;
    pub const SAMPLER: u32 = 1;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "particle texture",
            &[
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::TEXTURE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering).build(Self::SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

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

pub(crate) struct TerrainAtlasEntries<'a> {
    pub atlas0: &'a TextureView,
    pub atlas1: &'a TextureView,
    pub atlas2: &'a TextureView,
    pub atlas3: &'a TextureView,
    pub atlas_sampler: &'a Sampler,
}

impl<'a> TerrainAtlasEntries<'a> {
    pub const ATLAS0: u32 = 0;
    pub const ATLAS1: u32 = 1;
    pub const ATLAS2: u32 = 2;
    pub const ATLAS3: u32 = 3;
    pub const ATLAS_SAMPLER: u32 = 4;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "particle terrain atlas",
            &[
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(Self::ATLAS0, ShaderStages::FRAGMENT),
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(Self::ATLAS1, ShaderStages::FRAGMENT),
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(Self::ATLAS2, ShaderStages::FRAGMENT),
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(Self::ATLAS3, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(Self::ATLAS_SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 5] {
        [
            BindGroupEntry {
                binding: Self::ATLAS0,
                resource: BindingResource::TextureView(self.atlas0),
            },
            BindGroupEntry {
                binding: Self::ATLAS1,
                resource: BindingResource::TextureView(self.atlas1),
            },
            BindGroupEntry {
                binding: Self::ATLAS2,
                resource: BindingResource::TextureView(self.atlas2),
            },
            BindGroupEntry {
                binding: Self::ATLAS3,
                resource: BindingResource::TextureView(self.atlas3),
            },
            BindGroupEntry {
                binding: Self::ATLAS_SAMPLER,
                resource: BindingResource::Sampler(self.atlas_sampler),
            },
        ]
    }
}
