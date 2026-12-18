use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_layout::TEXT_FRAME_SIZE;

pub(crate) struct ShadowViewEntries<'a> {
    pub frame: &'a Buffer,
}

impl<'a> ShadowViewEntries<'a> {
    pub const FRAME: u32 = 0;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "entity shadow view",
            &[
                uniform_buffer_sized(false, NonZeroU64::new(TEXT_FRAME_SIZE))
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

pub(crate) struct ShadowTextureEntries<'a> {
    pub shadow_texture: &'a TextureView,
    pub shadow_sampler: &'a Sampler,
}

impl<'a> ShadowTextureEntries<'a> {
    pub const SHADOW_TEXTURE: u32 = 0;
    pub const SHADOW_SAMPLER: u32 = 1;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "entity shadow texture",
            &[
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::SHADOW_TEXTURE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(Self::SHADOW_SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::SHADOW_TEXTURE,
                resource: BindingResource::TextureView(self.shadow_texture),
            },
            BindGroupEntry {
                binding: Self::SHADOW_SAMPLER,
                resource: BindingResource::Sampler(self.shadow_sampler),
            },
        ]
    }
}
