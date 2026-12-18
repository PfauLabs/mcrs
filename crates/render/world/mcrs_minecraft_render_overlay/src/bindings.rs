use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_layout::TEXT_FRAME_SIZE;

pub(crate) struct OverlayViewEntries<'a> {
    pub frame: &'a Buffer,
}

impl<'a> OverlayViewEntries<'a> {
    pub const FRAME: u32 = 0;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "block overlay view",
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

pub(crate) struct CrackTextureEntries<'a> {
    pub crack_texture: &'a TextureView,
    pub crack_sampler: &'a Sampler,
}

impl<'a> CrackTextureEntries<'a> {
    pub const CRACK_TEXTURE: u32 = 0;
    pub const CRACK_SAMPLER: u32 = 1;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "block crack texture",
            &[
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::CRACK_TEXTURE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(Self::CRACK_SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::CRACK_TEXTURE,
                resource: BindingResource::TextureView(self.crack_texture),
            },
            BindGroupEntry {
                binding: Self::CRACK_SAMPLER,
                resource: BindingResource::Sampler(self.crack_sampler),
            },
        ]
    }
}
