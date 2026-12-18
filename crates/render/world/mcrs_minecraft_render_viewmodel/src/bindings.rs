use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, texture_2d_array, uniform_buffer_sized,
};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};
use bytemuck::{Pod, Zeroable};
use mcrs_minecraft_render_frame::RenderPath;
use mcrs_minecraft_render_sprites::{Sprites, Words};

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct ItemFrameUniform {
    pub clip_from_space: [f32; 16],
    pub section_flags: [i32; 4],
    pub light_params: [f32; 4],
    pub camera_offset_fog: [f32; 4],
    pub fog_color: [f32; 4],
    pub fog_ramps: [f32; 4],
}

pub(crate) const ITEM_FRAME_SIZE: u64 = size_of::<ItemFrameUniform>() as u64;

const _: () = assert!(ITEM_FRAME_SIZE == 144);
const _: () = assert!(ITEM_FRAME_SIZE.is_multiple_of(16));

pub(crate) struct FrameEntries<'a> {
    pub frame: &'a Buffer,
    pub lightmap_levels: &'a TextureView,
    pub lightmap_sampler: &'a Sampler,
}

impl<'a> FrameEntries<'a> {
    pub const FRAME: u32 = 0;
    pub const LIGHTMAP_LEVELS: u32 = 1;
    pub const LIGHTMAP_SAMPLER: u32 = 2;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "viewmodel frame",
            &[
                uniform_buffer_sized(false, NonZeroU64::new(ITEM_FRAME_SIZE))
                    .build(Self::FRAME, ShaderStages::VERTEX_FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::LIGHTMAP_LEVELS, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(Self::LIGHTMAP_SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 3] {
        [
            BindGroupEntry {
                binding: Self::FRAME,
                resource: self.frame.as_entire_binding(),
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

pub(crate) struct SkinEntries<'a> {
    pub skin_texture: &'a TextureView,
    pub skin_sampler: &'a Sampler,
}

impl<'a> SkinEntries<'a> {
    pub const SKIN_TEXTURE: u32 = 0;
    pub const SKIN_SAMPLER: u32 = 1;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "viewmodel skin",
            &[
                texture_2d(TextureSampleType::Float { filterable: true })
                    .build(Self::SKIN_TEXTURE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering)
                    .build(Self::SKIN_SAMPLER, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::SKIN_TEXTURE,
                resource: BindingResource::TextureView(self.skin_texture),
            },
            BindGroupEntry {
                binding: Self::SKIN_SAMPLER,
                resource: BindingResource::Sampler(self.skin_sampler),
            },
        ]
    }
}

pub(crate) struct SpriteEntries;

impl SpriteEntries {
    pub fn layout(path: RenderPath) -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "viewmodel sprites",
            &[
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(0, ShaderStages::FRAGMENT),
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(1, ShaderStages::FRAGMENT),
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(2, ShaderStages::FRAGMENT),
                texture_2d_array(TextureSampleType::Float { filterable: true })
                    .build(3, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::Filtering).build(4, ShaderStages::FRAGMENT),
                Words::layout(path).build(5, ShaderStages::FRAGMENT),
                Words::layout(path).build(6, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(sprites: &Sprites) -> [BindGroupEntry<'_>; 7] {
        [
            BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&sprites.atlases[0].view),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::TextureView(&sprites.atlases[1].view),
            },
            BindGroupEntry {
                binding: 2,
                resource: BindingResource::TextureView(&sprites.atlases[2].view),
            },
            BindGroupEntry {
                binding: 3,
                resource: BindingResource::TextureView(&sprites.atlases[3].view),
            },
            BindGroupEntry {
                binding: 4,
                resource: BindingResource::Sampler(&sprites.atlas_sampler),
            },
            BindGroupEntry {
                binding: 5,
                resource: sprites.frames.binding(),
            },
            BindGroupEntry {
                binding: 6,
                resource: sprites.table.binding(),
            },
        ]
    }
}
