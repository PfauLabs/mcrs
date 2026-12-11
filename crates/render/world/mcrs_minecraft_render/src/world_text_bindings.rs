use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_layout::TEXT_FRAME_SIZE;

pub mod world_text_view {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, Buffer, NonZeroU64, ShaderStages,
        TEXT_FRAME_SIZE, uniform_buffer_sized,
    };

    pub const FRAME: u32 = 0;

    pub struct Entries<'a> {
        pub frame: &'a Buffer,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "world text view",
            &[
                uniform_buffer_sized(false, NonZeroU64::new(TEXT_FRAME_SIZE))
                    .build(FRAME, ShaderStages::VERTEX),
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 1] {
        [BindGroupEntry {
            binding: FRAME,
            resource: entries.frame.as_entire_binding(),
        }]
    }
}

pub mod world_text_textures {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Sampler, SamplerBindingType,
        ShaderStages, TextureSampleType, TextureView, sampler, texture_2d,
    };

    pub const FONT_PAGE: u32 = 0;
    pub const FONT_SAMPLER: u32 = 1;
    pub const LIGHTMAP_LEVELS: u32 = 2;
    pub const LIGHTMAP_SAMPLER: u32 = 3;

    pub struct Entries<'a> {
        pub font_page: &'a TextureView,
        pub font_sampler: &'a Sampler,
        pub lightmap_levels: &'a TextureView,
        pub lightmap_sampler: &'a Sampler,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "world text texture",
            &[
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(FONT_PAGE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering).build(FONT_SAMPLER, ShaderStages::FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(LIGHTMAP_LEVELS, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(LIGHTMAP_SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 4] {
        [
            BindGroupEntry {
                binding: FONT_PAGE,
                resource: BindingResource::TextureView(entries.font_page),
            },
            BindGroupEntry {
                binding: FONT_SAMPLER,
                resource: BindingResource::Sampler(entries.font_sampler),
            },
            BindGroupEntry {
                binding: LIGHTMAP_LEVELS,
                resource: BindingResource::TextureView(entries.lightmap_levels),
            },
            BindGroupEntry {
                binding: LIGHTMAP_SAMPLER,
                resource: BindingResource::Sampler(entries.lightmap_sampler),
            },
        ]
    }
}
