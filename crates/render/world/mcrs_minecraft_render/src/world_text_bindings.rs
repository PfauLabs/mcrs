use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_layout::TEXT_FRAME_SIZE;

pub struct WorldTextViewEntries<'a> {
    pub frame: &'a Buffer,
}

impl<'a> WorldTextViewEntries<'a> {
    pub const FRAME: u32 = 0;

    pub(crate) fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "world text view",
            &[
                uniform_buffer_sized(false, NonZeroU64::new(TEXT_FRAME_SIZE))
                    .build(Self::FRAME, ShaderStages::VERTEX),
            ],
        )
    }

    pub(crate) fn entries(self) -> [BindGroupEntry<'a>; 1] {
        [BindGroupEntry {
            binding: Self::FRAME,
            resource: self.frame.as_entire_binding(),
        }]
    }
}

pub struct WorldTextTexturesEntries<'a> {
    pub font_page: &'a TextureView,
    pub font_sampler: &'a Sampler,
    pub lightmap_levels: &'a TextureView,
    pub lightmap_sampler: &'a Sampler,
}

impl<'a> WorldTextTexturesEntries<'a> {
    pub const FONT_PAGE: u32 = 0;
    pub const FONT_SAMPLER: u32 = 1;
    pub const LIGHTMAP_LEVELS: u32 = 2;
    pub const LIGHTMAP_SAMPLER: u32 = 3;

    pub(crate) fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "world text texture",
            &[
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::FONT_PAGE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(Self::FONT_SAMPLER, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::LIGHTMAP_LEVELS, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(Self::LIGHTMAP_SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub(crate) fn entries(self) -> [BindGroupEntry<'a>; 4] {
        [
            BindGroupEntry {
                binding: Self::FONT_PAGE,
                resource: BindingResource::TextureView(self.font_page),
            },
            BindGroupEntry {
                binding: Self::FONT_SAMPLER,
                resource: BindingResource::Sampler(self.font_sampler),
            },
            BindGroupEntry {
                binding: Self::LIGHTMAP_LEVELS,
                resource: BindingResource::TextureView(self.lightmap_levels),
            },
            BindGroupEntry {
                binding: Self::LIGHTMAP_SAMPLER,
                resource: BindingResource::Sampler(self.lightmap_sampler),
            },
        ]
    }
}
